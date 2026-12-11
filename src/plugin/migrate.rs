//! Bringing a map's plugin data up to the plugins' schemas as it opens.
//!
//! A map records, in [`Project::schemas`], the schema each plugin's data was
//! in when it was saved (1 for a plugin it does not name). A plugin whose
//! manifest `schema` is newer and that has a `migrate` hook gets each of its
//! entities once per step, `from` = the recorded schema up to its own minus
//! one, and returns the entity as the next schema stores it, or nil to keep it.
use super::registry::{self, Active};
use crate::{Entity, EntityKind, Project};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// One plugin's data brought from schema `from` to `to`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Migration {
    pub plugin: String,
    pub from: u32,
    pub to: u32,
    /// The entities its hook rewrote, in ID order.
    pub entities: Vec<String>,
}

impl Migration {
    /// `Migrated 3 entities to city schema 2`, for history and the log.
    pub fn describe(&self) -> String {
        let n = self.entities.len();
        let s = if n == 1 { "y" } else { "ies" };
        format!(
            "Migrated {n} entit{s} to {} schema {}",
            self.plugin, self.to
        )
    }
}

/// What to migrate for one plugin: found by [`plan`], run by [`apply`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub plugin: String,
    /// The kinds it defines, as an entity's `type`.
    pub kinds: BTreeSet<String>,
    pub from: u32,
    pub to: u32,
}

/// The schema a map is at for a plugin: as recorded, else 1.
pub fn recorded_schema(recorded: &BTreeMap<String, u32>, plugin: &str) -> u32 {
    recorded.get(plugin).copied().unwrap_or(1)
}

/// The `from` of each step that brings data at `recorded` to `schema`,
/// oldest first; none when it is already there (or newer).
pub fn steps(recorded: u32, schema: u32) -> std::ops::Range<u32> {
    recorded..schema.max(recorded)
}

/// What the map should record once its data is at the active plugins'
/// schemas: each active plugin's own, and the entries of plugins not in use
/// kept, so turning one off and on again does not lose its place.
pub fn current(active: &Active, recorded: &BTreeMap<String, u32>) -> BTreeMap<String, u32> {
    let mut next = recorded.clone();
    for plugin in &active.plugins {
        next.insert(plugin.id().to_owned(), plugin.manifest.schema);
    }
    next
}

/// The active plugins whose data in a map at `recorded` is behind and that
/// have a `migrate` hook, in plugin order.
pub fn plan(active: &Active, recorded: &BTreeMap<String, u32>) -> Vec<Plan> {
    let kinds = active.kinds();
    active
        .plugins
        .iter()
        .filter(|p| p.manifest.hooks.migrate.is_some())
        .filter_map(|p| {
            let from = recorded_schema(recorded, p.id());
            let to = p.manifest.schema;
            (!steps(from, to).is_empty()).then(|| Plan {
                plugin: p.id().to_owned(),
                kinds: kinds
                    .iter()
                    .filter(|(_, owner)| owner == p.id())
                    .map(|(kind, _)| kind.clone())
                    .collect(),
                from,
                to,
            })
        })
        .collect()
}

/// The entities a plugin's hook sees: those of its kinds, and those of
/// kinds no active plugin defines (a kind it has since renamed), by ID.
pub fn select(project: &Project, own: &BTreeSet<String>, known: &BTreeSet<String>) -> Vec<String> {
    project
        .entities
        .values()
        .filter(|e| match &e.kind {
            EntityKind::Custom { kind, .. } => own.contains(kind) || !known.contains(kind),
            _ => false,
        })
        .map(|e| e.id.clone())
        .collect()
}

/// Runs `plans` in order with `hook(plan, entity, from)`; each plan's
/// entities are chosen once, before its first step. Rewrites the project's
/// entities but not its record; returns each plan's result.
pub fn apply(
    project: &mut Project,
    plans: &[Plan],
    known: &BTreeSet<String>,
    mut hook: impl FnMut(&Plan, &Value, u32) -> Result<Option<Value>, String>,
) -> Result<Vec<Migration>, String> {
    let mut done = Vec::new();
    for plan in plans {
        let ids = select(project, &plan.kinds, known);
        let mut changed = BTreeSet::new();
        for from in steps(plan.from, plan.to) {
            for id in &ids {
                let Some(entity) = project.entities.get(id) else {
                    continue;
                };
                let problem = |e: String| {
                    format!(
                        "plugin `{}` could not migrate `{id}` from schema {from}: {e}",
                        plan.plugin
                    )
                };
                let value = serde_json::to_value(entity).map_err(|e| problem(e.to_string()))?;
                let Some(next) = hook(plan, &value, from).map_err(problem)? else {
                    continue;
                };
                if next == value {
                    continue;
                }
                let next: Entity =
                    serde_json::from_value(next).map_err(|e| problem(e.to_string()))?;
                if &next.id != id {
                    return Err(problem(format!("it returned the ID `{}`", next.id)));
                }
                project.entities.insert(id.clone(), next);
                changed.insert(id.clone());
            }
        }
        done.push(Migration {
            plugin: plan.plugin.clone(),
            from: plan.from,
            to: plan.to,
            entities: changed.into_iter().collect(),
        });
    }
    Ok(done)
}

/// Runs the active plugins' `migrate` hooks on `project`, whose data is at
/// `recorded`. Returns each migrated plugin's result; the caller records
/// [`current`] with the rewritten entities.
pub fn run(
    project: &mut Project,
    recorded: &BTreeMap<String, u32>,
) -> Result<Vec<Migration>, String> {
    let active = registry::active();
    let plans = plan(&active, recorded);
    if plans.is_empty() {
        return Ok(Vec::new());
    }
    let known = active.kinds().into_iter().map(|(kind, _)| kind).collect();
    let mut hooks = BTreeMap::new();
    for plan in &plans {
        let plugin = active
            .plugin(&plan.plugin)
            .expect("planned from the active plugins");
        let script = plugin.manifest.hooks.migrate.as_deref().unwrap_or_default();
        let source = plugin.file(script)?.to_owned();
        hooks.insert(plan.plugin.clone(), (source, active.modules(&plan.plugin)));
    }
    apply(project, &plans, &known, |plan, entity, from| {
        let (source, modules) = &hooks[&plan.plugin];
        crate::script::run_migration(source, modules, entity, from)
    })
}

/// Migrates the entities that `commands` put (a pending proposal's), as
/// [`run`] does the map's, returning how many it rewrote. A proposal made
/// before an older plugin schema was current still carries that shape.
pub fn commands(
    commands: &mut [crate::editor::Command],
    recorded: &BTreeMap<String, u32>,
) -> Result<usize, String> {
    use crate::editor::Command;
    let active = registry::active();
    let plans = plan(&active, recorded);
    if plans.is_empty() {
        return Ok(0);
    }
    let known: BTreeSet<String> = active.kinds().into_iter().map(|(kind, _)| kind).collect();
    let mut changed = 0;
    for plan in &plans {
        let plugin = active
            .plugin(&plan.plugin)
            .expect("planned from the active plugins");
        let script = plugin.manifest.hooks.migrate.as_deref().unwrap_or_default();
        let source = plugin.file(script)?.to_owned();
        let modules = active.modules(&plan.plugin);
        for command in commands.iter_mut() {
            let Command::Put { entity } = command else {
                continue;
            };
            let EntityKind::Custom { kind, .. } = &entity.kind else {
                continue;
            };
            if !(plan.kinds.contains(kind) || !known.contains(kind)) {
                continue;
            }
            let id = entity.id.clone();
            let problem = |e: String| {
                format!(
                    "plugin `{}` could not migrate `{id}` in a proposal from schema {}: {e}",
                    plan.plugin, plan.from
                )
            };
            let mut value = serde_json::to_value(&*entity).map_err(|e| problem(e.to_string()))?;
            let before = value.clone();
            for from in steps(plan.from, plan.to) {
                if let Some(next) = crate::script::run_migration(&source, &modules, &value, from)
                    .map_err(problem)?
                {
                    value = next;
                }
            }
            if value != before {
                let next: Entity =
                    serde_json::from_value(value).map_err(|e| problem(e.to_string()))?;
                if next.id != id {
                    return Err(problem(format!("it returned the ID `{}`", next.id)));
                }
                *entity = next;
                changed += 1;
            }
        }
    }
    Ok(changed)
}

/// [`run`], returning the IDs of the entities it changed.
pub fn migrate(
    project: &mut Project,
    recorded: &BTreeMap<String, u32>,
) -> Result<Vec<String>, String> {
    let ids: BTreeSet<String> = run(project, recorded)?
        .into_iter()
        .flat_map(|m| m.entities)
        .collect();
    Ok(ids.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn custom(id: &str, kind: &str, width: f64) -> Entity {
        let data = json!({"width": width}).as_object().unwrap().clone();
        Entity::new(
            id,
            id,
            EntityKind::Custom {
                kind: kind.into(),
                data,
            },
        )
    }

    fn map() -> Project {
        let mut project = Project::new("old");
        for e in [
            custom("a", "trail", 4.),
            custom("b", "hut", 10.),
            custom("c", "path", 2.),
            Entity::new(
                "d",
                "d",
                EntityKind::Instance {
                    prefab: "tree".into(),
                    pivot: None,
                },
            ),
        ] {
            project.entities.insert(e.id.clone(), e);
        }
        project
    }

    fn plan_for(plugin: &str, kinds: &[&str], from: u32, to: u32) -> Plan {
        Plan {
            plugin: plugin.into(),
            kinds: kinds.iter().map(|k| k.to_string()).collect(),
            from,
            to,
        }
    }

    fn set(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|k| k.to_string()).collect()
    }

    #[test]
    fn steps_run_from_the_recorded_schema_to_one_below_the_plugins() {
        assert_eq!(steps(1, 1).collect::<Vec<_>>(), Vec::<u32>::new());
        assert_eq!(steps(1, 3).collect::<Vec<_>>(), vec![1, 2]);
        assert_eq!(steps(2, 4).collect::<Vec<_>>(), vec![2, 3]);
        // A map saved by a newer plugin is left alone.
        assert!(steps(5, 3).is_empty());
        let recorded = BTreeMap::from([("city".to_string(), 2)]);
        assert_eq!(recorded_schema(&recorded, "city"), 2);
        assert_eq!(recorded_schema(&recorded, "other"), 1);
    }

    #[test]
    fn selection_takes_own_kinds_and_kinds_no_plugin_defines() {
        let project = map();
        let known = set(&["trail", "hut"]);
        assert_eq!(select(&project, &set(&["trail"]), &known), ["a", "c"]);
        assert_eq!(select(&project, &set(&["hut"]), &known), ["b", "c"]);
        let known = set(&["trail", "hut", "path"]);
        assert_eq!(select(&project, &set(&["trail"]), &known), ["a"]);
    }

    #[test]
    fn each_step_runs_once_per_entity_in_order() {
        let mut project = map();
        let known = set(&["trail", "hut", "path"]);
        let plans = [plan_for("city", &["trail", "path"], 1, 4)];
        let mut calls = Vec::new();
        let done = apply(&mut project, &plans, &known, |_, entity, from| {
            let id = entity["id"].as_str().unwrap().to_owned();
            calls.push((id.clone(), from));
            // Step 2 doubles widths; the others keep the entity.
            if from != 2 {
                return Ok(None);
            }
            let mut next = entity.clone();
            let w = next["kind"]["width"].as_f64().unwrap();
            next["kind"]["width"] = json!(w * 2.);
            Ok(Some(next))
        })
        .unwrap();
        assert_eq!(
            calls,
            [("a", 1), ("c", 1), ("a", 2), ("c", 2), ("a", 3), ("c", 3)]
                .map(|(id, from)| (id.to_string(), from))
        );
        assert_eq!(
            done,
            [Migration {
                plugin: "city".into(),
                from: 1,
                to: 4,
                entities: vec!["a".into(), "c".into()],
            }]
        );
        let EntityKind::Custom { data, .. } = &project.entities["a"].kind else {
            panic!()
        };
        assert_eq!(data["width"], json!(8.));
        assert_eq!(project.entities["b"], map().entities["b"]);
        assert_eq!(done[0].describe(), "Migrated 2 entities to city schema 4");
    }

    #[test]
    fn a_later_step_sees_the_earlier_ones_result() {
        let mut project = map();
        let known = set(&["trail"]);
        let plans = [plan_for("city", &["trail"], 1, 3)];
        let mut seen = Vec::new();
        apply(&mut project, &plans, &known, |_, entity, from| {
            if entity["id"] != "a" {
                return Ok(None);
            }
            seen.push(entity["kind"]["width"].clone());
            let mut next = entity.clone();
            next["kind"]["width"] = json!(from * 100);
            Ok(Some(next))
        })
        .unwrap();
        assert_eq!(seen, [json!(4.0), json!(100)]);
    }

    #[test]
    fn unchanged_results_are_not_counted_and_errors_name_plugin_and_entity() {
        let mut project = map();
        let known = set(&["trail"]);
        let plans = [plan_for("city", &["trail"], 1, 2)];
        let done = apply(&mut project, &plans, &known, |_, e, _| Ok(Some(e.clone()))).unwrap();
        assert!(done[0].entities.is_empty());
        let error = apply(&mut project, &plans, &known, |_, e, _| {
            if e["id"] == "a" {
                Err("bad road".into())
            } else {
                Ok(None)
            }
        })
        .unwrap_err();
        assert!(error.contains("`city`") && error.contains("`a`") && error.contains("bad road"));
        let error = apply(&mut project, &plans, &known, |_, e, _| {
            let mut next = e.clone();
            next["id"] = json!("z");
            Ok(Some(next))
        })
        .unwrap_err();
        assert!(error.contains("`z`"), "{error}");
    }
}
