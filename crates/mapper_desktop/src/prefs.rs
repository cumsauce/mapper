//! The editor's own settings, for every map this user opens: a Luau file,
//! `settings.luau` beside the installed plugins, that returns a table. It
//! is written with the defaults when missing and read again whenever it is
//! saved; a mistake is shown in the status bar and the last good settings
//! stay. See docs/settings.md.
use super::*;
use serde::Deserialize;
use std::time::{Duration, Instant, SystemTime};

/// What a new settings file holds: every setting at its default, explained.
pub const TEMPLATE: &str = r#"-- Mapper's editor settings, for every map you open. Saved changes apply at
-- once; a mistake shows in the status bar and the last good settings stay.
-- Leave a setting out for its default. See docs/settings.md.
return {
	camera = {
		-- Meters a second the camera flies with W A S D, Q and E.
		speed = 18,
		-- How many times faster it flies while Shift is held.
		sprint = 6,
		-- Radians the view turns per pixel dragged with the right button.
		look = 0.003,
	},
}
"#;

#[derive(Resource, Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Prefs {
    pub camera: CameraPrefs,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CameraPrefs {
    pub speed: f32,
    pub sprint: f32,
    pub look: f32,
}

impl Default for CameraPrefs {
    fn default() -> Self {
        Self {
            speed: 18.,
            sprint: 6.,
            look: 0.003,
        }
    }
}

impl Prefs {
    /// The settings a file's text gives, or what is wrong with it.
    pub fn parse(source: &str) -> Result<Self, String> {
        let lua = mlua::Lua::new();
        let started = Instant::now();
        lua.set_interrupt(move |_| {
            if started.elapsed() > Duration::from_secs(1) {
                Err(mlua::Error::runtime("the settings ran for too long"))
            } else {
                Ok(mlua::VmState::Continue)
            }
        });
        let value: mlua::Value = lua
            .set_memory_limit(16 << 20)
            .and_then(|_| lua.sandbox(true))
            .and_then(|_| lua.load(source).set_name("settings").eval())
            .map_err(|e| e.to_string())?;
        let prefs: Self = match value {
            mlua::Value::Nil => Self::default(),
            value => mlua::LuaSerdeExt::from_value(&lua, value).map_err(|e| e.to_string())?,
        };
        prefs.check()?;
        Ok(prefs)
    }

    fn check(&self) -> Result<(), String> {
        let c = &self.camera;
        for (name, value) in [("speed", c.speed), ("sprint", c.sprint), ("look", c.look)] {
            if !(value.is_finite() && value > 0.) {
                return Err(format!(
                    "camera.{name} must be a number over 0, not {value}"
                ));
            }
        }
        Ok(())
    }
}

/// Where this user's settings file is.
pub fn path() -> Result<PathBuf, String> {
    let plugins = mapper::plugin::library()?;
    let folder = plugins.parent().ok_or("no folder for the settings")?;
    Ok(folder.join("settings.luau"))
}

/// The file's text, written with the defaults first when there is none.
fn read(path: &Path) -> Result<String, String> {
    if !path.exists() {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        std::fs::write(path, TEMPLATE).map_err(|e| e.to_string())?;
    }
    std::fs::read_to_string(path).map_err(|e| e.to_string())
}

/// Reads the settings file at start and again whenever it changes.
pub(super) fn watch(
    mut prefs: ResMut<Prefs>,
    mut view: ResMut<View>,
    mut seen: Local<Option<Option<SystemTime>>>,
    mut next: Local<Option<Instant>>,
) {
    // Tests keep to the defaults and never touch the user's files.
    if cfg!(test) {
        return;
    }
    let now = Instant::now();
    if next.is_some_and(|at| now < at) {
        return;
    }
    *next = Some(now + Duration::from_millis(500));
    let Ok(path) = path() else {
        return;
    };
    let changed = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    if seen.as_ref() == Some(&changed) && changed.is_some() {
        return;
    }
    let first = seen.is_none();
    *seen = Some(changed);
    match read(&path).and_then(|text| Prefs::parse(&text)) {
        Ok(read) => {
            if *prefs != read {
                *prefs = read;
            }
            if !first {
                view.status = "Settings applied".into();
            }
        }
        Err(error) => view.status = format!("Settings not applied ({}): {error}", path.display()),
    }
    // A file written just now has a time of its own: read it as seen.
    if first {
        *seen = Some(std::fs::metadata(&path).and_then(|m| m.modified()).ok());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_template_holds_the_defaults() {
        assert_eq!(Prefs::parse(TEMPLATE), Ok(Prefs::default()));
    }

    #[test]
    fn left_out_settings_keep_their_defaults() -> Result<(), String> {
        let prefs = Prefs::parse("return { camera = { speed = 40 } }")?;
        assert_eq!(prefs.camera.speed, 40.);
        assert_eq!(prefs.camera.sprint, CameraPrefs::default().sprint);
        assert_eq!(Prefs::parse("return {}")?, Prefs::default());
        Ok(())
    }

    #[test]
    fn mistakes_are_named() {
        let typo = Prefs::parse("return { camera = { sped = 40 } }");
        assert!(typo.as_ref().is_err_and(|e| e.contains("sped")), "{typo:?}");
        let zero = Prefs::parse("return { camera = { sprint = 0 } }");
        assert!(
            zero.as_ref().is_err_and(|e| e.contains("sprint")),
            "{zero:?}"
        );
        assert!(Prefs::parse("return {").is_err());
        assert!(Prefs::parse("while true do end").is_err());
    }
}
