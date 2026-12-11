#[cfg(unix)]
mod attach;
mod mcp;

use mapper::workspace::{SharedWorkspace, Workspace};
use mapper_network::Collaboration;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut path = None;
    let mut headless = false;
    let mut with_mcp = false;
    let mut offer = false;
    let mut share = Vec::new();
    let mut join = None;
    let mut name = None;
    let mut arguments = std::env::args_os().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.to_str() {
            Some("--mcp") => headless = true,
            Some("--with-mcp") => with_mcp = true,
            // A headless stand-in for a window, for tests.
            Some("--offer") => offer = true,
            Some("--open") => {
                path = Some(PathBuf::from(
                    arguments.next().ok_or("--open needs a project path")?,
                ))
            }
            Some("--share" | "--invite-agent") => {
                share.push((
                    argument == "--invite-agent",
                    PathBuf::from(
                        arguments
                            .next()
                            .ok_or("Share requires a new invite file path")?,
                    ),
                ));
            }
            Some("--join") => {
                join = Some(PathBuf::from(
                    arguments.next().ok_or("--join needs an invite file")?,
                ));
            }
            Some("--name") => {
                name = Some(
                    arguments
                        .next()
                        .ok_or("--name needs a display name")?
                        .into_string()
                        .map_err(|_| "Display name is not UTF-8")?,
                );
            }
            Some("--test-plugin") => {
                let plugin = arguments
                    .next()
                    .ok_or("--test-plugin needs a plugin folder or preinstalled id")?;
                let only = arguments
                    .next()
                    .map(|o| o.into_string().map_err(|_| "Test filter is not UTF-8"))
                    .transpose()?;
                if let Some(extra) = arguments.next() {
                    return Err(format!("Unknown argument {}", extra.to_string_lossy()).into());
                }
                let passed = test_plugin(&PathBuf::from(plugin), only.as_deref())?;
                std::process::exit(if passed { 0 } else { 1 });
            }
            Some("--help" | "-h") => {
                println!(
                    "mapper [--open PROJECT] [--mcp | --with-mcp]\n\
                     mapper --open PROJECT --share INVITE [--invite-agent AGENT_INVITE]\n\
                     mapper --join INVITE --name NAME [--mcp]\n\
                     mapper --test-plugin FOLDER|ID [FILTER]\n\
                     --share         Host and write a human editor invite\n\
                     --invite-agent  Host and write an MCP agent invite\n\
                     --mcp           Run the stdio MCP service. It works in an open\n\
                     \x20               window's map when there is one\n\
                     --with-mcp      Run a native editor with a local stdio MCP session\n\
                     --test-plugin   Run a plugin's tests/ (those whose file/name\n\
                     \x20               contains FILTER) and exit 1 on a failure"
                );
                return Ok(());
            }
            _ => return Err(format!("Unknown argument {}", argument.to_string_lossy()).into()),
        }
    }

    if join.is_some() && (path.is_some() || !share.is_empty()) {
        return Err("Join a shared map or open and host a local map in a separate process.".into());
    }
    if join.is_some() && with_mcp {
        return Err("Use separate invites for a desktop editor and an MCP client.".into());
    }
    let session: SharedWorkspace = Arc::new(Mutex::new(Workspace::new(path)?));
    let collaboration = if let Some(invite) = join {
        Some(Collaboration::join(
            &invite,
            name.unwrap_or_else(|| if headless { "Agent" } else { "Collaborator" }.into()),
            session.clone(),
        )?)
    } else if !share.is_empty() {
        let host = Collaboration::host(session.clone())?;
        for (agent, path) in share {
            host.new_invite(agent, &path)?;
            eprintln!("Mapper invite saved to {}", path.display());
        }
        Some(host)
    } else {
        None
    };

    if headless {
        #[cfg(unix)]
        {
            if offer {
                attach::offer(session.clone(), collaboration.clone());
            } else if collaboration.is_none() {
                return attach::serve(session);
            }
        }
        return mcp::serve(session, collaboration);
    }

    #[cfg(feature = "desktop")]
    {
        if with_mcp {
            let session = Arc::clone(&session);
            let collaboration = collaboration.clone();
            std::thread::spawn(move || {
                if let Err(error) = mcp::serve(session, collaboration) {
                    eprintln!("Mapper MCP: {error}");
                }
            });
        }
        #[cfg(unix)]
        attach::offer(session.clone(), collaboration.clone());
        let _ = offer;
        mapper_desktop::run(session, collaboration);
        Ok(())
    }

    #[cfg(not(feature = "desktop"))]
    {
        let _ = with_mcp;
        Err("This build excludes the desktop feature. Use --mcp.".into())
    }
}

/// Runs the tests of the plugin in folder `plugin` (or of the preinstalled
/// plugin with that id, whose tests ship only with the source), printing
/// each failure and a summary. True when all pass.
fn test_plugin(plugin: &Path, only: Option<&str>) -> Result<bool, Box<dyn std::error::Error>> {
    use mapper::plugin::registry::{self, Active, Plugin};
    let plugin = if plugin.is_dir() {
        Arc::new(Plugin::read(plugin)?)
    } else if let Some(shipped) = registry::preinstalled()
        .iter()
        .find(|p| Some(p.id()) == plugin.to_str())
    {
        return Err(format!(
            "`{}` is preinstalled; its tests ship with Mapper's source, not the app. \
             Run them from a checkout with `mapper --test-plugin builtin/{}`.",
            shipped.id(),
            shipped.id()
        )
        .into());
    } else {
        return Err(format!(
            "{} is neither a plugin folder nor a preinstalled plugin id",
            plugin.display()
        )
        .into());
    };
    let home = plugin.home.clone().expect("a plugin read from a folder");
    let tests = home.join("tests");
    let active = Arc::new(Active::for_test(plugin.clone()));
    let outcome = mapper::testing::test_plugin(plugin.clone(), &tests, active, only);
    for failure in &outcome.failed {
        println!("FAIL {}: {failure}", plugin.id());
    }
    println!("{} tests ran, {} failed", outcome.ran, outcome.failed.len());
    if outcome.ran == 0 {
        match only {
            Some(only) => eprintln!("No test of {} matches {only}", tests.display()),
            None => eprintln!("{} holds no tests", tests.display()),
        }
    }
    Ok(outcome.ran > 0 && outcome.failed.is_empty())
}
