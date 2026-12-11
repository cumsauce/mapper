//! Tools that change the map: world, edits, shaping, plugins, selection, proposals and history.

use super::*;

#[tool_router(router = edits_router, vis = "pub(super)")]
impl Server {
    /// Replace the map-wide settings: clear color and atmosphere (with its air
    /// and sun path, which aims the Sun light). Applies
    /// directly; a joined agent needs the host's direct-edit permission.
    #[tool]
    fn set_world(
        &self,
        Parameters(args): Parameters<SetWorld>,
    ) -> Result<CallToolResult, ErrorData> {
        let mut session = self.session()?;
        session.authorize(args.doc).map_err(problem)?;
        if let Some(guest) = self.attached() {
            let heads = session.heads();
            drop(session);
            let receipt = guest
                .remote_edit_receipt(
                    args.doc,
                    heads,
                    Uuid::new_v4(),
                    RemoteEdit::World {
                        author: args.author,
                        world: args.world.clone(),
                        commands: Vec::new(),
                    },
                )
                .map_err(problem)?;
            return Ok(CallToolResult::structured(
                json!({"world": args.world, "heads": receipt.heads}),
            ));
        }
        // Under this server's actor, so map_history can undo it.
        let heads = session.heads();
        let edit = RemoteEdit::World {
            author: args.author,
            world: args.world,
            commands: Vec::new(),
        };
        session
            .execute_remote(
                &self.actor.to_string(),
                &Uuid::new_v4().to_string(),
                heads,
                edit,
            )
            .map_err(problem)?;
        Ok(CallToolResult::structured(json!({
            "world": session.editor.project.world, "heads": session.heads(),
        })))
    }

    #[tool]
    fn edit_map(&self, Parameters(args): Parameters<EditMap>) -> Result<CallToolResult, ErrorData> {
        let mut session = self.session()?;
        session.authorize(args.doc).map_err(problem)?;
        let base = self
            .inspected
            .lock()
            .map_err(|_| problem("MCP edit state unavailable".into()))?
            .as_ref()
            .filter(|(doc, _)| *doc == args.doc)
            .map(|(_, base)| base.clone());
        let heads = args.base_heads.or(base).unwrap_or_else(|| session.heads());
        // Only a patch reads the base here. A guest may send heads it has not
        // received yet, which the host resolves.
        let base = if args.commands.iter().any(|c| c["command"] == "patch") {
            session.project_at(&heads).map_err(problem)?
        } else {
            Project::new("")
        };
        let commands = expand_patches(&base, args.commands).map_err(problem)?;
        let operation = args.operation_id.unwrap_or_else(Uuid::new_v4);
        let edit = if args.suggest {
            RemoteEdit::Propose {
                author: args.author,
                description: args.description,
                commands,
            }
        } else {
            RemoteEdit::Edit {
                author: args.author,
                description: args.description,
                commands,
            }
        };
        let (response, revision, heads) = if let Some(remote) = self.attached() {
            drop(session);
            let receipt = remote
                .remote_edit_receipt(args.doc, heads, operation, edit)
                .map_err(problem)?;
            (receipt.result, receipt.revision, receipt.heads)
        } else {
            let result = session
                .execute_remote(&self.actor.to_string(), &operation.to_string(), heads, edit)
                .map_err(problem)?;
            (result, session.editor.project.revision, session.heads())
        };
        Ok(CallToolResult::structured(json!({
            "revision": revision, "heads": heads, "operation_id": operation,
            "proposal": match response { RemoteResponse::Proposal(id) => Some(id), _ => None },
        })))
    }

    /// Sculpt terrain, edit meshes and UVs, drop things onto the ground, manage groups, and run
    /// plugin ops such as the city's road, city_fill and river (describe_op lists them). The operations
    /// run in order on the current map and are submitted as one edit. After a
    /// timeout, inspect the map before retrying.
    #[tool]
    fn shape_map(
        &self,
        Parameters(args): Parameters<ShapeMap>,
    ) -> Result<CallToolResult, ErrorData> {
        // The commands come from the current map, so that is their base, not
        // whatever was last inspected.
        let (shaped, heads) = {
            let mut session = self.session()?;
            session.authorize(args.doc).map_err(problem)?;
            let root = session.root().ok().map(PathBuf::from);
            let shaped =
                mapper::shaping::apply_in(&session.editor.project, root.as_deref(), &args.ops)
                    .map_err(problem)?;
            (shaped, session.heads())
        };
        let commands = shaped.commands;
        // A script set the world: it lands with the entity edits as one step.
        if let Some(world) = shaped.world {
            if args.suggest {
                return Err(problem(
                    "these ops change the world settings, which cannot be suggested".into(),
                ));
            }
            let operation = args.operation_id.unwrap_or_else(Uuid::new_v4);
            let base = args.base_heads.unwrap_or(heads);
            let edit = RemoteEdit::World {
                author: args.author,
                world,
                commands,
            };
            if let Some(guest) = self.attached() {
                let receipt = guest
                    .remote_edit_receipt(args.doc, base, operation, edit)
                    .map_err(problem)?;
                return Ok(CallToolResult::structured(json!({
                    "revision": receipt.revision, "heads": receipt.heads,
                    "operation_id": operation, "world": true,
                })));
            }
            let mut session = self.session()?;
            session
                .execute_remote(&self.actor.to_string(), &operation.to_string(), base, edit)
                .map_err(problem)?;
            return Ok(CallToolResult::structured(json!({
                "revision": session.editor.project.revision, "heads": session.heads(),
                "operation_id": operation, "world": true,
            })));
        }
        let commands = commands
            .into_iter()
            .map(serde_json::to_value)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| problem(error.to_string()))?;
        self.edit_map(Parameters(EditMap {
            doc: args.doc,
            author: args.author,
            description: args.description,
            suggest: args.suggest,
            commands,
            operation_id: args.operation_id,
            base_heads: args.base_heads.or(Some(heads)),
        }))
    }

    /// Every plugin with its tools and parameters, and whether this map's
    /// project uses it. Preinstalled plugins (`preinstalled: true`) ship with
    /// Mapper and are on unless the project turns them off; installed ones
    /// are off unless it turns them on. Run a tool with the `plugin` op of
    /// shape_map.
    #[tool]
    fn list_plugins(
        &self,
        Parameters(args): Parameters<Document>,
    ) -> Result<CallToolResult, ErrorData> {
        let (_, _, root) = self.snapshot(args.doc)?;
        let library = mapper::plugin::library().map_err(problem)?;
        let (installed, problems) = mapper::plugin::installed(&library);
        let project = root
            .map(|folder| mapper::plugin::project(&folder))
            .transpose()
            .map_err(problem)?;
        let settings = project
            .as_ref()
            .map(|(_, settings)| settings.clone())
            .unwrap_or_default();
        let missing: Vec<_> = settings
            .plugins
            .iter()
            .filter(|id| {
                !installed.contains_key(*id)
                    && mapper::plugin::registry::preinstalled_plugin(id).is_none()
            })
            .collect();
        let preinstalled = mapper::plugin::registry::preinstalled()
            .iter()
            .map(|p| (&p.manifest, true));
        let plugins: Vec<_> = preinstalled
            .chain(
                installed
                    .values()
                    .filter(|m| mapper::plugin::registry::preinstalled_plugin(&m.id).is_none())
                    .map(|m| (m, false)),
            )
            .map(|(manifest, shipped)| {
                json!({
                    "enabled": mapper::plugin::is_enabled(&settings, &manifest.id),
                    "preinstalled": shipped,
                    "plugin": manifest,
                })
            })
            .collect();
        let mut problems = problems;
        problems.extend(
            mapper::plugin::registry::Active::new(mapper::plugin::registry::enabled(
                Some(&library),
                &settings,
            ))
            .problems,
        );
        Ok(CallToolResult::structured(json!({
            "project": project.map(|(root, settings)| json!({"folder": root, "name": settings.name})),
            "plugins": plugins,
            "enabled_but_not_installed": missing,
            "problems": problems,
        })))
    }

    /// Install a plugin (folder or zip) for this user, remove one, or enable or disable
    /// one for this map's project (preinstalled ones too; they cannot be removed). Installing replaces an earlier copy, so
    /// install again after editing a plugin.
    #[tool]
    fn manage_plugins(
        &self,
        Parameters(args): Parameters<ManagePlugins>,
    ) -> Result<CallToolResult, ErrorData> {
        let (_, _, root) = self.snapshot(args.doc)?;
        let library = mapper::plugin::library().map_err(problem)?;
        let id = || {
            args.id
                .as_deref()
                .ok_or_else(|| problem("give `id`".into()))
        };
        let folder = || {
            root.as_deref().ok_or_else(|| {
                problem("save the map first, so that it belongs to a project".into())
            })
        };
        let done = match args.action {
            PluginAction::Install => {
                let from = args
                    .path
                    .as_deref()
                    .ok_or_else(|| problem("give `path`".into()))?;
                if !from.is_absolute() {
                    return Err(problem("`path` must be absolute".into()));
                }
                let manifest = mapper::plugin::install(&library, from).map_err(problem)?;
                json!({"installed": manifest.id, "version": manifest.version})
            }
            PluginAction::Remove => {
                mapper::plugin::remove(&library, id()?).map_err(problem)?;
                json!({"removed": args.id})
            }
            PluginAction::Enable | PluginAction::Disable => {
                let on = matches!(args.action, PluginAction::Enable);
                let folder = folder()?;
                mapper::plugin::enable(&library, folder, id()?, on).map_err(problem)?;
                let active = mapper::plugin::registry::for_folder(Some(folder));
                let ids: Vec<&str> = active.plugins.iter().map(|p| p.id()).collect();
                json!({"enabled": ids})
            }
        };
        Ok(CallToolResult::structured(done))
    }

    /// Show an agent's active selection in the desktop viewport.
    #[tool]
    fn select_objects(
        &self,
        Parameters(args): Parameters<Selection>,
    ) -> Result<CallToolResult, ErrorData> {
        let mut session = self.session()?;
        session.authorize(args.doc).map_err(problem)?;
        if let Some(remote) = self.attached() {
            remote.publish(Presence {
                selected: args.ids.clone(),
                action: Some("Selected objects".into()),
                ..Presence::default()
            });
        }
        session.select(args.author, args.ids).map_err(problem)?;
        Ok(CallToolResult::structured(
            json!({"selection": session.latest_activity}),
        ))
    }

    /// List proposed batches waiting for human review.
    #[tool]
    fn list_proposals(
        &self,
        Parameters(args): Parameters<Document>,
    ) -> Result<CallToolResult, ErrorData> {
        let session = self.session()?;
        session.authorize(args.doc).map_err(problem)?;
        Ok(CallToolResult::structured(
            json!({"proposals": session.proposals()}),
        ))
    }

    /// Undo or redo your own latest change. A step someone else has since
    /// changed is skipped with an error, and the next call reaches the one before.
    #[tool]
    fn map_history(
        &self,
        Parameters(args): Parameters<History>,
    ) -> Result<CallToolResult, ErrorData> {
        let mut session = self.session()?;
        session.authorize(args.doc).map_err(problem)?;
        let edit = RemoteEdit::History {
            author: args.author,
            redo: args.redo,
        };
        let heads = session.heads();
        let operation = Uuid::new_v4();
        let result = if let Some(remote) = self.attached() {
            drop(session);
            remote
                .remote_edit(args.doc, heads, operation, edit)
                .map_err(problem)?
        } else {
            let result = session
                .execute_remote(&self.actor.to_string(), &operation.to_string(), heads, edit)
                .map_err(problem)?;
            drop(session);
            result
        };
        let session = self.session()?;
        Ok(CallToolResult::structured(json!({
            "changed": matches!(result, RemoteResponse::History(true)),
            "revision": session.editor.project.revision,
        })))
    }
}
