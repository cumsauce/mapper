//! One shared editing session for the desktop and MCP entry points.
use crate::{
    Command, Editor, Project,
    collab::{CollabDocument, Transaction},
};
use serde::Deserialize;
use serde::Serialize;
use std::io::Write;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use uuid::Uuid;

pub type SharedWorkspace = Arc<Mutex<Workspace>>;

#[derive(Clone, Serialize)]
pub struct Activity {
    pub author: String,
    pub description: String,
    pub selection: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProposedEdit {
    pub id: u64,
    pub description: String,
    pub author: String,
    pub commands: Vec<Command>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Pending {
    preview: ProposedEdit,
    edit: Option<Transaction>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RemoteEdit {
    Edit {
        author: String,
        description: String,
        commands: Vec<Command>,
    },
    Propose {
        author: String,
        description: String,
        commands: Vec<Command>,
    },
    Review {
        id: u64,
        accept: bool,
    },
    History {
        author: String,
        redo: bool,
    },
    World {
        author: String,
        world: crate::World,
        /// Entity edits that belong to the same undo step.
        #[serde(default)]
        commands: Vec<Command>,
    },
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RemoteResponse {
    Applied,
    Proposal(u64),
    History(bool),
}
pub struct EditBase {
    pub document: u64,
    pub heads: Vec<String>,
}

pub type RemoteCallback =
    Arc<dyn Fn(RemoteEdit, Option<EditBase>) -> Result<RemoteResponse> + Send + Sync>;

pub struct Workspace {
    pub editor: Editor,
    pub collab: CollabDocument,
    remote: Option<RemoteCallback>,
    saved_heads: Vec<String>,
    pub document_id: u64,
    pub path: Option<PathBuf>,
    pub latest_activity: Option<Activity>,
    pub generation: u64,
    saved_revision: u64,
    next_proposal: u64,
    pending: BTreeMap<u64, Pending>,
    /// What opening the map migrated (see `plugin::migrate`), until another opens.
    pub migrated: Vec<crate::plugin::migrate::Migration>,
}

type Result<T> = std::result::Result<T, String>;

impl Workspace {
    pub fn new(path: Option<PathBuf>) -> Result<Self> {
        let initial = Project::new("Untitled");
        let mut collab = CollabDocument::new(&initial, Uuid::new_v4())?;
        let saved_heads = collab.heads();
        let mut session = Self {
            editor: Editor::new(initial).map_err(|e| e.to_string())?,
            collab,
            remote: None,
            saved_heads,
            document_id: 1,
            path: None,
            latest_activity: None,
            generation: 0,
            saved_revision: 0,
            next_proposal: 1,
            pending: BTreeMap::new(),
            migrated: Vec::new(),
        };
        if let Some(path) = path {
            session.open(path)?;
        }
        Ok(session)
    }

    pub fn dirty(&self) -> bool {
        self.collab.clone().heads() != self.saved_heads
    }

    pub fn authorize(&self, doc: u64) -> Result<()> {
        if doc != self.document_id {
            return Err(format!(
                "document {doc} is closed. Inspect the active document for its ID."
            ));
        }
        Ok(())
    }

    pub fn root(&self) -> Result<&Path> {
        self.path
            .as_deref()
            .and_then(Path::parent)
            .ok_or_else(|| "Save the map to choose a project directory.".into())
    }

    pub fn open(&mut self, path: PathBuf) -> Result<()> {
        if self.remote.is_some() {
            return Err("Leave the shared session before opening another map.".into());
        }
        self.ensure_can_replace()?;
        let path = std::path::absolute(path).map_err(|e| e.to_string())?;
        // Its project's plugins read and check its kinds, so they come first.
        crate::plugin::registry::activate(path.parent());
        let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
        // Read unchecked: data from an older plugin schema passes once migrated.
        if let Ok(mut collab) = CollabDocument::load_unchecked(&bytes) {
            let saved_heads = collab.heads();
            let recorded = collab.project_unchecked()?.schemas;
            let migrated = migrate_document(&mut collab)?;
            let project = collab.project()?;
            self.replace(project, Some(path))?;
            // Recording the schemas alone changes nothing to save.
            self.saved_heads = if migrated.is_empty() {
                collab.heads()
            } else {
                saved_heads
            };
            self.collab = collab;
            self.load_proposals()?;
            self.migrate_proposals(&recorded)?;
            self.report_migration(migrated);
            Ok(())
        } else {
            let mut project: Project = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            let recorded = project.schemas.clone();
            let migrated = crate::plugin::migrate::run(&mut project, &recorded)?;
            project.schemas =
                crate::plugin::migrate::current(&crate::plugin::registry::active(), &recorded);
            self.replace(project, Some(path))?;
            self.report_migration(migrated);
            Ok(())
        }
    }

    /// Brings the commands of pending proposals up to the plugins' schemas
    /// (see `plugin::migrate::commands`), as the map's own entities were,
    /// and stores each again against the map as it now stands.
    fn migrate_proposals(&mut self, recorded: &BTreeMap<String, u32>) -> Result<()> {
        let ids: Vec<u64> = self.pending.keys().copied().collect();
        for id in ids {
            let mut preview = self.pending[&id].preview.clone();
            if crate::plugin::migrate::commands(&mut preview.commands, recorded)? == 0 {
                continue;
            }
            let base = self.collab.heads();
            let edit = self.collab.commands(
                actor_id(&preview.author),
                Uuid::new_v4(),
                base,
                preview.commands.clone(),
            )?;
            self.pending.insert(
                id,
                Pending {
                    preview,
                    edit: Some(edit),
                },
            );
            self.persist_proposal(id)?;
        }
        Ok(())
    }

    fn report_migration(&mut self, migrated: Vec<crate::plugin::migrate::Migration>) {
        let changed: Vec<_> = migrated
            .into_iter()
            .filter(|m| !m.entities.is_empty())
            .collect();
        if !changed.is_empty() {
            self.latest_activity = Some(Activity {
                author: MIGRATION_AUTHOR.into(),
                description: describe_migrations(&changed),
                selection: changed.iter().flat_map(|m| m.entities.clone()).collect(),
            });
        }
        self.migrated = changed;
    }

    /// Records the active plugins' schemas for those the map does not name
    /// yet (a new map, a plugin turned on since it opened), as their data
    /// is current. Entries already there are kept: a migration and its
    /// undo maintain them.
    fn record_new_schemas(&mut self) -> Result<()> {
        let mut project = self.collab.project()?;
        let active = crate::plugin::registry::active();
        let mut changed = false;
        for plugin in &active.plugins {
            if !project.schemas.contains_key(plugin.id()) {
                project
                    .schemas
                    .insert(plugin.id().to_owned(), plugin.manifest.schema);
                changed = true;
            }
        }
        if changed {
            let heads = self.collab.heads();
            let tx = self.collab.replace_project(
                actor_id(RECORD_AUTHOR),
                Uuid::new_v4(),
                heads,
                project,
            )?;
            self.collab.apply(tx)?;
            self.editor = Editor::new(self.collab.project()?).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn create(&mut self, name: String) -> Result<()> {
        if self.remote.is_some() {
            return Err("Leave the shared session before creating another map.".into());
        }
        self.ensure_can_replace()?;
        crate::plugin::registry::activate(None);
        self.replace(Project::new(name), None)
    }

    fn ensure_can_replace(&self) -> Result<()> {
        if self.dirty() || !self.pending.is_empty() {
            return Err(
                "Save the current map and resolve its proposals before opening another.".into(),
            );
        }
        Ok(())
    }

    fn replace(&mut self, project: Project, path: Option<PathBuf>) -> Result<()> {
        let editor = Editor::new(project).map_err(|e| e.to_string())?;
        self.saved_revision = editor.project.revision;
        self.collab = CollabDocument::new(&editor.project, Uuid::new_v4())?;
        self.saved_heads = self.collab.heads();
        self.editor = editor;
        self.path = path;
        self.document_id += 1;
        self.generation += 1;
        self.latest_activity = None;
        self.migrated = Vec::new();
        Ok(())
    }

    /// Fold the map's history into one change, keeping the newest `keep`
    /// operations for undo. Heads from before it are no longer known.
    pub fn compact(&mut self, keep: usize) -> Result<()> {
        if self.remote.is_some() {
            return Err("Shared maps are compacted by the host.".into());
        }
        if !self.pending.is_empty() {
            return Err("Resolve the proposals before compacting.".into());
        }
        self.collab = self.collab.squashed(Uuid::new_v4(), keep)?;
        self.saved_heads = Vec::new();
        self.generation += 1;
        Ok(())
    }

    pub fn save(&mut self, path: Option<PathBuf>) -> Result<()> {
        if self.remote.is_some() {
            return Err("Shared maps are saved by the host.".into());
        }
        let path = path
            .or_else(|| self.path.clone())
            .ok_or("Choose a path for the map.")?;
        let path = std::path::absolute(path).map_err(|e| e.to_string())?;
        self.record_new_schemas()?;
        let bytes = self.collab.save();
        let parent = path.parent().ok_or("invalid save path")?;
        let tmp = parent.join(format!(".mapper-{}.tmp", Uuid::new_v4()));
        let result = (|| -> Result<()> {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp)
                .map_err(|e| e.to_string())?;
            file.write_all(&bytes).map_err(|e| e.to_string())?;
            file.sync_all().map_err(|e| e.to_string())?;
            std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
            Ok(())
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(tmp);
        }
        result?;
        self.saved_heads = self.collab.heads();
        self.path = Some(path);
        crate::plugin::registry::activate(self.root().ok());
        self.saved_revision = self.editor.project.revision;
        self.generation += 1;
        Ok(())
    }

    pub fn proposals(&self) -> Vec<ProposedEdit> {
        self.pending
            .values()
            .map(|pending| pending.preview.clone())
            .collect()
    }

    pub fn propose(
        &mut self,
        author: String,
        description: String,
        commands: Vec<Command>,
    ) -> Result<u64> {
        if let Some(remote) = &self.remote {
            return match remote(
                RemoteEdit::Propose {
                    author,
                    description,
                    commands,
                },
                None,
            )? {
                RemoteResponse::Proposal(id) => Ok(id),
                _ => Err("invalid remote response".into()),
            };
        }
        if commands.is_empty() {
            return Err("A proposal needs at least one edit.".into());
        }
        let id = self.next_proposal;
        self.next_proposal += 1;
        let base = self.collab.heads();
        let edit =
            self.collab
                .commands(actor_id(&author), Uuid::new_v4(), base, commands.clone())?;
        self.pending.insert(
            id,
            Pending {
                preview: ProposedEdit {
                    id,
                    author,
                    description,
                    commands,
                },
                edit: Some(edit),
            },
        );
        self.persist_proposal(id)?;
        self.generation += 1;
        Ok(id)
    }

    pub fn review(&mut self, id: u64, accept: bool) -> Result<()> {
        self.review_as(actor_id("You"), id, accept)
    }

    /// Accepting is the reviewer's own action, so it lands in their undo history.
    fn review_as(&mut self, reviewer: Uuid, id: u64, accept: bool) -> Result<()> {
        if let Some(remote) = &self.remote {
            return match remote(RemoteEdit::Review { id, accept }, None)? {
                RemoteResponse::Applied => Ok(()),
                _ => Err("invalid remote response".into()),
            };
        }
        let pending = self
            .pending
            .get(&id)
            .ok_or_else(|| format!("Unknown proposal {id}"))?;
        if accept {
            let mut edit = pending
                .edit
                .clone()
                .ok_or("proposal has no local transaction")?;
            edit.actor = reviewer;
            self.collab.apply(edit)?;
            self.editor = Editor::new(self.collab.project()?).map_err(|e| e.to_string())?;
            self.latest_activity = Some(Activity {
                author: pending.preview.author.clone(),
                description: pending.preview.description.clone(),
                selection: affected_selection(&pending.preview.commands),
            });
        }
        self.pending.remove(&id);
        self.collab
            .put_metadata(&format!("p:{id}"), None, Uuid::new_v4())?;
        self.generation += 1;
        Ok(())
    }

    pub fn edit(
        &mut self,
        author: String,
        description: String,
        commands: Vec<Command>,
    ) -> Result<()> {
        let base = self.edit_base();
        self.edit_at(base, author, description, commands)
    }

    pub fn edit_base(&mut self) -> EditBase {
        EditBase {
            document: self.document_id,
            heads: self.collab.heads(),
        }
    }

    pub fn edit_at(
        &mut self,
        base: EditBase,
        author: String,
        description: String,
        commands: Vec<Command>,
    ) -> Result<()> {
        self.authorize(base.document)?;
        if commands.is_empty() {
            return Err("An edit needs at least one command.".into());
        }
        if let Some(remote) = &self.remote {
            return match remote(
                RemoteEdit::Edit {
                    author,
                    description,
                    commands,
                },
                Some(base),
            )? {
                RemoteResponse::Applied => Ok(()),
                _ => Err("invalid remote response".into()),
            };
        }
        let selection = affected_selection(&commands);
        let tx = self
            .collab
            .commands(actor_id(&author), Uuid::new_v4(), base.heads, commands)?;
        self.collab.apply(tx)?;
        self.editor = Editor::new(self.collab.project()?).map_err(|e| e.to_string())?;
        self.latest_activity = Some(Activity {
            author,
            description,
            selection,
        });
        self.generation += 1;
        Ok(())
    }

    pub fn select(&mut self, author: String, selection: Vec<String>) -> Result<()> {
        for id in &selection {
            if !self.editor.project.entities.contains_key(id) {
                return Err(format!("Unknown object {id}"));
            }
        }
        self.latest_activity = Some(Activity {
            author,
            description: "Selected objects".into(),
            selection,
        });
        self.generation += 1;
        Ok(())
    }

    /// Undo or redo the author's latest change. `Ok(false)` means there is none.
    pub fn history(&mut self, author: String, redo: bool) -> Result<bool> {
        if let Some(remote) = &self.remote {
            return match remote(RemoteEdit::History { author, redo }, None)? {
                RemoteResponse::History(changed) => Ok(changed),
                _ => Err("invalid remote response".into()),
            };
        }
        self.history_as(actor_id(&author), Uuid::new_v4(), author, redo)
    }

    fn history_as(&mut self, actor: Uuid, id: Uuid, author: String, redo: bool) -> Result<bool> {
        let result = if redo {
            self.collab.redo(actor, id)
        } else {
            self.collab.undo(actor, id)
        };
        // A skipped step also changes the document, so refresh either way.
        if !matches!(result, Ok(false)) {
            self.editor = Editor::new(self.collab.project()?).map_err(|e| e.to_string())?;
            self.generation += 1;
        }
        if matches!(result, Ok(true)) {
            self.latest_activity = Some(Activity {
                author,
                description: if redo { "Redo".into() } else { "Undo".into() },
                selection: Vec::new(),
            });
        }
        result
    }
    fn persist_proposal(&mut self, id: u64) -> Result<()> {
        let pending = self.pending.get(&id).ok_or("proposal missing")?;
        let tx = pending.edit.as_ref().ok_or("proposal has no transaction")?;
        let data = serde_json::to_string(pending).map_err(|e| e.to_string())?;
        if !self.collab.metadata(&format!("o:{}", tx.id))?.is_empty() {
            return Err("operation ID already used by an edit".into());
        }
        self.collab
            .put_metadata(&format!("q:{}", tx.id), Some(&data), tx.actor)?;
        self.collab
            .put_metadata(&format!("p:{id}"), Some(&data), tx.actor)
    }
    fn load_proposals(&mut self) -> Result<()> {
        self.pending.clear();
        for (_, value) in self.collab.metadata("p:")? {
            let pending: Pending = serde_json::from_str(&value).map_err(|e| e.to_string())?;
            self.next_proposal = self.next_proposal.max(pending.preview.id + 1);
            self.pending.insert(pending.preview.id, pending);
        }
        Ok(())
    }
    pub fn set_definitions(
        &mut self,
        author: String,
        definitions: Option<crate::definitions::Definitions>,
    ) -> Result<()> {
        if self.remote.is_some() {
            return Err("definitions must be changed by the host".into());
        }
        let mut project = self.collab.project()?;
        project.definitions = definitions;
        let heads = self.collab.heads();
        let tx = self
            .collab
            .replace_project(actor_id(&author), Uuid::new_v4(), heads, project)?;
        self.collab.apply(tx)?;
        self.editor = Editor::new(self.collab.project()?).map_err(|e| e.to_string())?;
        self.generation += 1;
        Ok(())
    }
    pub fn set_world(&mut self, author: String, world: crate::World) -> Result<()> {
        self.change_world(author, world, Vec::new())
    }

    /// World settings and the entity edits that go with them, as one undo step.
    pub fn change_world(
        &mut self,
        author: String,
        world: crate::World,
        commands: Vec<Command>,
    ) -> Result<()> {
        if let Some(remote) = &self.remote {
            return remote(
                RemoteEdit::World {
                    author,
                    world,
                    commands,
                },
                None,
            )
            .map(|_| ());
        }
        let heads = self.collab.heads();
        self.world_as(actor_id(&author), Uuid::new_v4(), heads, world, commands)
    }

    fn world_as(
        &mut self,
        actor: Uuid,
        id: Uuid,
        base: Vec<String>,
        world: crate::World,
        commands: Vec<Command>,
    ) -> Result<()> {
        let mut project = self.collab.project_at_heads(&base)?;
        if !commands.is_empty() {
            let mut editor = Editor::new(project).map_err(|e| e.to_string())?;
            editor.apply(commands).map_err(|e| e.to_string())?;
            project = editor.project;
        }
        let path = |world: &crate::World| world.atmosphere.as_ref().and_then(|a| a.sun.clone());
        if let Some(sun) = path(&world).filter(|sun| Some(sun) != path(&project.world).as_ref()) {
            sun.aim(&mut project.entities);
        }
        project.world = world;
        let tx = self.collab.replace_project(actor, id, base, project)?;
        if self.collab.apply(tx)? {
            self.editor = Editor::new(self.collab.project()?).map_err(|e| e.to_string())?;
            self.generation += 1;
        }
        Ok(())
    }
    pub fn install_remote_proposals(&mut self, proposals: Vec<ProposedEdit>) {
        self.pending = proposals
            .into_iter()
            .map(|preview| {
                (
                    preview.id,
                    Pending {
                        preview,
                        edit: None,
                    },
                )
            })
            .collect();
        self.generation += 1;
    }
    pub fn set_remote(&mut self, remote: Option<RemoteCallback>) {
        self.remote = remote;
    }
    pub fn crdt_bytes(&mut self) -> Result<Vec<u8>> {
        Ok(self.collab.save())
    }
    pub fn crdt_delta(&mut self, heads: &[String]) -> Result<Vec<u8>> {
        self.collab.save_after(heads)
    }
    pub fn install_remote_delta(&mut self, doc_id: u64, bytes: &[u8]) -> Result<()> {
        self.authorize(doc_id)?;
        let mut candidate = self.collab.clone();
        candidate.load_incremental(bytes)?;
        let editor = Editor::new(candidate.project()?).map_err(|e| e.to_string())?;
        self.editor = editor;
        self.collab = candidate;
        self.load_proposals()?;
        self.generation += 1;
        Ok(())
    }
    pub fn heads(&mut self) -> Vec<String> {
        self.collab.heads()
    }
    /// The map as it was at `heads`.
    pub fn project_at(&mut self, heads: &[String]) -> Result<crate::Project> {
        self.collab.project_at_heads(heads)
    }
    pub fn install_remote(
        &mut self,
        doc_id: u64,
        bytes: &[u8],
        root: Option<PathBuf>,
    ) -> Result<()> {
        let mut collab = CollabDocument::load(bytes)?;
        let project = collab.project()?;
        let editor = Editor::new(project).map_err(|e| e.to_string())?;
        self.document_id = doc_id;
        self.path = root;
        self.editor = editor;
        self.saved_heads = collab.heads();
        self.collab = collab;
        self.generation += 1;
        Ok(())
    }
    pub fn execute_remote(
        &mut self,
        actor: &str,
        op_id: &str,
        base_heads: Vec<String>,
        action: RemoteEdit,
    ) -> Result<RemoteResponse> {
        let actor = Uuid::parse_str(actor).map_err(|e| e.to_string())?;
        let id = Uuid::parse_str(op_id).map_err(|e| e.to_string())?;
        match action {
            RemoteEdit::Edit {
                author,
                description,
                commands,
            } => {
                if !self.collab.metadata(&format!("q:{id}"))?.is_empty() {
                    return Err("operation ID already used by a proposal".into());
                }
                let selection = affected_selection(&commands);
                let tx = self.collab.commands(actor, id, base_heads, commands)?;
                let changed = self.collab.apply(tx)?;
                if changed {
                    self.editor = Editor::new(self.collab.project()?).map_err(|e| e.to_string())?;
                    self.latest_activity = Some(Activity {
                        author,
                        description,
                        selection,
                    });
                    self.generation += 1;
                }
                Ok(RemoteResponse::Applied)
            }
            RemoteEdit::Propose {
                author,
                description,
                commands,
            } => {
                if let Some((_, data)) =
                    self.collab.metadata(&format!("q:{id}"))?.into_iter().next()
                {
                    let previous: Pending =
                        serde_json::from_str(&data).map_err(|e| e.to_string())?;
                    let tx = previous.edit.as_ref().ok_or("invalid proposal record")?;
                    if tx.actor != actor
                        || tx.base != base_heads
                        || previous.preview.commands != commands
                        || previous.preview.author != author
                        || previous.preview.description != description
                    {
                        return Err("operation ID reused with different content".into());
                    }
                    return Ok(RemoteResponse::Proposal(previous.preview.id));
                }
                if let Some(pending) = self
                    .pending
                    .values()
                    .find(|p| p.edit.as_ref().is_some_and(|tx| tx.id == id))
                {
                    return Ok(RemoteResponse::Proposal(pending.preview.id));
                }
                let proposal_id = self.next_proposal;
                self.next_proposal += 1;
                let edit = self
                    .collab
                    .commands(actor, id, base_heads, commands.clone())?;
                self.pending.insert(
                    proposal_id,
                    Pending {
                        preview: ProposedEdit {
                            id: proposal_id,
                            author,
                            description,
                            commands,
                        },
                        edit: Some(edit),
                    },
                );
                self.persist_proposal(proposal_id)?;
                self.generation += 1;
                Ok(RemoteResponse::Proposal(proposal_id))
            }
            RemoteEdit::Review { id, accept } => {
                self.review_as(actor, id, accept)?;
                Ok(RemoteResponse::Applied)
            }
            RemoteEdit::World {
                author: _,
                world,
                commands,
            } => {
                self.world_as(actor, id, base_heads, world, commands)?;
                Ok(RemoteResponse::Applied)
            }
            RemoteEdit::History { author, redo } => Ok(RemoteResponse::History(
                self.history_as(actor, id, author, redo)?,
            )),
        }
    }
}

/// Whose undo history a migration lands in: the person at the window.
const MIGRATION_AUTHOR: &str = "You";
/// Who records plugin schemas that need no migration; nobody undoes it.
const RECORD_AUTHOR: &str = "Mapper";

/// Migrates an opened map's plugin data (see `plugin::migrate`) and records
/// the active plugins' schemas. Rewritten entities and their plugins'
/// schemas are one edit in the person's undo history; the other plugins'
/// schemas are recorded apart, as nothing about their data changed. Returns
/// the plugins whose hooks rewrote entities.
fn migrate_document(collab: &mut CollabDocument) -> Result<Vec<crate::plugin::migrate::Migration>> {
    use crate::plugin::{migrate, registry};
    let active = registry::active();
    let mut project = collab.project_unchecked()?;
    let recorded = project.schemas.clone();
    let migrated: Vec<_> = migrate::run(&mut project, &recorded)?
        .into_iter()
        .filter(|m| !m.entities.is_empty())
        .collect();
    if !migrated.is_empty() {
        for m in &migrated {
            project.schemas.insert(m.plugin.clone(), m.to);
        }
        let heads = collab.heads();
        let tx = collab.replace_project(
            actor_id(MIGRATION_AUTHOR),
            Uuid::new_v4(),
            heads,
            project.clone(),
        )?;
        collab.apply(tx)?;
    }
    let schemas = migrate::current(&active, &project.schemas);
    if schemas != project.schemas {
        project.schemas = schemas;
        let heads = collab.heads();
        let tx = collab.replace_project(actor_id(RECORD_AUTHOR), Uuid::new_v4(), heads, project)?;
        collab.apply(tx)?;
    }
    Ok(migrated)
}

fn describe_migrations(migrated: &[crate::plugin::migrate::Migration]) -> String {
    migrated
        .iter()
        .map(crate::plugin::migrate::Migration::describe)
        .collect::<Vec<_>>()
        .join("; ")
}

fn affected_selection(commands: &[Command]) -> Vec<String> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Put { entity } => Some(entity.id.clone()),
            Command::Delete { .. } => None,
        })
        .collect()
}

fn actor_id(name: &str) -> Uuid {
    let mut bytes = [0u8; 16];
    let mut h = 0xcbf29ce484222325u64;
    for b in name.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x100000001b3);
    }
    bytes[..8].copy_from_slice(&h.to_be_bytes());
    bytes[8..].copy_from_slice(&h.rotate_left(29).to_be_bytes());
    Uuid::from_bytes(bytes)
}

#[cfg(test)]
mod tests;
