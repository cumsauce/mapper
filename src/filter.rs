//! Which entities a reader wants: by ID, kind, group, name or plan area.
//! MCP's `inspect_map` and scripts' `map.find` share it.
use crate::Entity;
use serde::Deserialize;

/// A plan rectangle, `[x, z]` corners in meters.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
pub struct Area {
    pub min: [f32; 2],
    pub max: [f32; 2],
}

/// Every field given must match; none given matches everything.
#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Filter {
    /// Only these IDs.
    #[serde(default)]
    pub ids: Option<Vec<String>>,
    /// The kind's `type`, such as `brush` or `road`.
    #[serde(default)]
    pub kind: Option<String>,
    /// The entity's group, exactly.
    #[serde(default)]
    pub group: Option<String>,
    /// Part of the ID or name, ignoring case.
    #[serde(default)]
    pub name: Option<String>,
    /// Where the origin stands on the plan.
    #[serde(default)]
    pub area: Option<Area>,
}

impl Filter {
    pub fn matches(&self, entity: &Entity) -> bool {
        let wanted = self.name.as_ref().map(|name| name.to_lowercase());
        let [x, _, z] = entity.transform.translation;
        self.ids.as_ref().is_none_or(|ids| ids.contains(&entity.id))
            && self
                .group
                .as_ref()
                .is_none_or(|group| entity.group.as_ref() == Some(group))
            && wanted.as_ref().is_none_or(|wanted| {
                entity.id.to_lowercase().contains(wanted)
                    || entity.name.to_lowercase().contains(wanted)
            })
            && self
                .kind
                .as_ref()
                .is_none_or(|k| crate::generate::tag(&entity.kind) == k)
            && self.area.is_none_or(|area| {
                x >= area.min[0] && x <= area.max[0] && z >= area.min[1] && z <= area.max[1]
            })
    }
}
