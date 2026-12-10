//! The people editing the map and their suggested edits, under the
//! Inspector (`ui/people.luau`), as described UI. This module makes their
//! data (`ctx.people`) and reads their `editor:` actions:
//!
//! - `follow:<participant>` (read by `header_ui::action`);
//! - `suggest:<participant>:<on | off>`, `revoke:<participant>`: what a
//!   host lets someone do;
//! - `preview:<id>`, `accept:<id>`, `reject:<id>`: a suggested edit.
use super::*;
use serde_json::{Value, json};

/// The people and suggestions: `{ presence, host, people, proposals }`.
pub fn model(
    view: &View,
    workspace: &mapper::workspace::Workspace,
    network: Option<&Network>,
) -> Value {
    let people: Vec<Value> = view
        .participants
        .iter()
        .map(|p| {
            json!({
                "id": p.id,
                "name": p.name,
                "agent": p.agent,
                "suggest": p.suggest,
                "following": view.follow.as_deref() == Some(p.id.as_str()),
            })
        })
        .collect();
    let proposals: Vec<Value> = workspace
        .proposals()
        .iter()
        .map(|p| {
            json!({
                "id": p.id.to_string(),
                "author": p.author,
                "description": p.description,
                "previewing": view.proposal == Some(p.id),
            })
        })
        .collect();
    json!({
        "presence": view.show_presence,
        "host": network.is_some_and(|n| n.0.is_host()),
        "people": people,
        "proposals": proposals,
    })
}

/// What one of its actions does.
pub fn action(name: &str) -> Option<Action> {
    let (verb, rest) = name.split_once(':')?;
    Some(match verb {
        "suggest" => {
            let (id, on) = rest.rsplit_once(':')?;
            Action::Suggest(id.into(), on == "on")
        }
        "revoke" => Action::Revoke(rest.into()),
        "preview" => Action::Preview(rest.parse().ok()?),
        "accept" => Action::Review(rest.parse().ok()?, true),
        "reject" => Action::Review(rest.parse().ok()?, false),
        _ => return None,
    })
}
