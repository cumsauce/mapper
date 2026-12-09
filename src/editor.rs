//! The editor: commands, applying them, suggestions, undo and redo.

use super::*;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum Command {
    Put { entity: Entity },
    Delete { id: EntityId },
}
impl Command {
    pub(super) fn id(&self) -> &str {
        match self {
            Self::Put { entity } => &entity.id,
            Self::Delete { id } => id,
        }
    }
}
#[derive(Debug, Clone)]
pub struct Suggestion {
    pub(super) commands: Vec<Command>,
    pub(super) expected: BTreeMap<EntityId, u64>,
}
#[derive(Debug, Clone)]
pub(super) struct Change {
    pub(super) before: BTreeMap<EntityId, Option<Entity>>,
    pub(super) after: BTreeMap<EntityId, Option<Entity>>,
}
/// Revisions are monotonic for each ID, including deleted IDs and undo/redo.
#[derive(Debug)]
pub struct Editor {
    pub project: Project,
    pub(super) revisions: BTreeMap<EntityId, u64>,
    pub(super) undo: Vec<Change>,
    pub(super) redo: Vec<Change>,
}
impl Editor {
    pub fn new(project: Project) -> Result<Self, Error> {
        project.validate()?;
        let revisions = project
            .entities
            .iter()
            .map(|(id, e)| (id.clone(), e.revision))
            .collect();
        Ok(Self {
            project,
            revisions,
            undo: Vec::new(),
            redo: Vec::new(),
        })
    }
    pub(super) fn revision(&self, id: &str) -> u64 {
        self.revisions.get(id).copied().unwrap_or(0)
    }
    pub fn suggest(&self, commands: Vec<Command>) -> Suggestion {
        let expected = commands
            .iter()
            .map(|c| (c.id().to_owned(), self.revision(c.id())))
            .collect();
        Suggestion { commands, expected }
    }
    pub fn accept(&mut self, suggestion: Suggestion) -> Result<(), Error> {
        for (id, expected) in suggestion.expected {
            if self.revision(&id) != expected {
                return Err(Error::Conflict(id));
            }
        }
        self.apply(suggestion.commands)
    }
    pub fn apply(&mut self, commands: Vec<Command>) -> Result<(), Error> {
        if commands.is_empty() {
            return Ok(());
        }
        let ids: BTreeSet<_> = commands.iter().map(|c| c.id().to_owned()).collect();
        let before = ids
            .iter()
            .map(|id| (id.clone(), self.project.entities.get(id).cloned()))
            .collect();
        let mut next = self.project.clone();
        for command in commands {
            match command {
                Command::Put { entity } => {
                    if entity.id.is_empty() {
                        return Err(Error::Invalid("entity id cannot be empty".into()));
                    }
                    validate_entity(&entity)?;
                    next.entities.insert(entity.id.clone(), entity);
                }
                Command::Delete { id } => {
                    if next.entities.remove(&id).is_none() {
                        return Err(Error::Missing(id));
                    }
                }
            }
        }
        let after = ids
            .iter()
            .map(|id| (id.clone(), next.entities.get(id).cloned()))
            .collect();
        self.restore(&after);
        self.undo.push(Change { before, after });
        self.redo.clear();
        Ok(())
    }
    pub(super) fn restore(&mut self, values: &BTreeMap<EntityId, Option<Entity>>) {
        self.project.revision += 1;
        for (id, value) in values {
            let revision = self.revision(id) + 1;
            self.revisions.insert(id.clone(), revision);
            match value {
                Some(entity) => {
                    let mut e = entity.clone();
                    e.revision = revision;
                    self.project.entities.insert(id.clone(), e);
                }
                None => {
                    self.project.entities.remove(id);
                }
            }
        }
    }
    pub fn undo(&mut self) -> bool {
        if let Some(change) = self.undo.pop() {
            self.restore(&change.before);
            self.redo.push(change);
            true
        } else {
            false
        }
    }
    pub fn redo(&mut self) -> bool {
        if let Some(change) = self.redo.pop() {
            self.restore(&change.after);
            self.undo.push(change);
            true
        } else {
            false
        }
    }
}
