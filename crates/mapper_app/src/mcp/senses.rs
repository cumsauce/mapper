//! Read-only tools: describe_op, inspection, audits, geometry, views, routes and spawns.

use super::*;

#[tool_router(router = senses_router, vis = "pub(super)")]
impl Server {
    /// List edit operations or describe one with an example and its authoritative JSON schema.
    #[tool]
    fn describe_op(
        &self,
        Parameters(args): Parameters<DescribeOp>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(CallToolResult::structured(
            describe_operation(args.kind.as_deref()).map_err(problem)?,
        ))
    }

    /// Inspect the active document and its authored objects. On a large map,
    /// start with summary, then read the entities you need in full by ids,
    /// group, name, kind or area.
    #[tool]
    fn inspect_map(
        &self,
        Parameters(filter): Parameters<Inspect>,
    ) -> Result<CallToolResult, ErrorData> {
        let mut session = self.session()?;
        let heads = session.heads();
        *self
            .inspected
            .lock()
            .map_err(|_| problem("MCP edit state unavailable".into()))? =
            Some((session.document_id, heads.clone()));
        let (project, matched) =
            inspected_project(&session.editor.project, &filter).map_err(problem)?;
        Ok(CallToolResult::structured(json!({
            "doc": session.document_id, "path": session.path, "dirty": session.dirty(),
            "heads": heads, "actor": self.attached().and_then(|guest| guest.actor()).unwrap_or_else(|| self.actor.to_string()), "connected": self.attached().is_none_or(|guest| guest.connected()),
            "project": project, "activity": session.latest_activity,
            "matched": matched, "total": session.editor.project.entities.len(),
            "window": self.window,
        })))
    }

    /// Check authoring, viewport, spatial query, and BSN export readiness without modifying the map.
    #[tool]
    fn audit_map(
        &self,
        Parameters(args): Parameters<AuditMap>,
    ) -> Result<CallToolResult, ErrorData> {
        let (project, heads, root) = self.snapshot(args.doc)?;
        let report = audit_map(&project, root.as_deref(), args.output_path.as_deref());
        Ok(CallToolResult::structured(json!({
            "doc": args.doc,
            "heads": heads,
            "revision": project.revision,
            "audit": report,
        })))
    }

    /// Query world bounds and optionally a ray hit or nearest surface on evaluated map geometry.
    #[tool]
    fn inspect_geometry(
        &self,
        Parameters(args): Parameters<InspectGeometry>,
    ) -> Result<CallToolResult, ErrorData> {
        let (project, heads, root) = self.snapshot(args.doc)?;
        let scope = args.scope.into();
        let geometry =
            Geometry::evaluate(&project, root.as_deref(), scope, args.entity_ids.as_deref())
                .map_err(problem)?;
        let hit = args
            .probe
            .map(|probe| {
                geometry.probe(match probe {
                    MapProbe::Ray {
                        origin,
                        direction,
                        max_distance_m,
                    } => Probe::Ray {
                        origin,
                        direction,
                        max_distance_m,
                    },
                    MapProbe::Nearest {
                        point,
                        max_distance_m,
                    } => Probe::Nearest {
                        point,
                        max_distance_m,
                    },
                })
            })
            .transpose()
            .map_err(problem)?
            .flatten();
        let bounds = geometry
            .bounds()
            .map(|bounds| json!({ "min": bounds.min, "max": bounds.max }));
        Ok(CallToolResult::structured(json!({
            "doc": args.doc,
            "heads": heads,
            "revision": project.revision,
            "bounds": bounds,
            "hit": hit,
            "unavailable": geometry.unavailable,
        })))
    }

    /// Measure nearest surface separation between two visible map entities and return witness points.
    #[tool]
    fn measure_geometry(
        &self,
        Parameters(args): Parameters<MeasureGeometry>,
    ) -> Result<CallToolResult, ErrorData> {
        let (project, heads, root) = self.snapshot(args.doc)?;
        let ids = [args.a, args.b];
        let geometry = Geometry::evaluate(&project, root.as_deref(), args.scope.into(), Some(&ids))
            .map_err(problem)?;
        let pair = measure_pair(
            geometry,
            &ids[0],
            &ids[1],
            args.clearance_m,
            args.solid_overlap,
        )
        .map_err(problem)?;
        Ok(CallToolResult::structured(json!({
            "doc": args.doc,
            "heads": heads,
            "revision": project.revision,
            "a": ids[0],
            "b": ids[1],
            "scope": args.scope,
            "measurement": pair.measurement,
            "solid": pair.solid,
            "solid_unavailable": pair.solid_unavailable,
            "unavailable": pair.unavailable,
        })))
    }

    /// List the tiling materials saved in Modeler's library, as a brush or
    /// terrain `material` value with the meters one repeat covers, what it
    /// was saved as and a picture of each on a sphere. Save a new one with
    /// Modeler's `material_catalog` to make it appear here.
    #[tool]
    fn list_materials(
        &self,
        Parameters(args): Parameters<ListMaterials>,
    ) -> Result<CallToolResult, ErrorData> {
        const MOST: usize = 24;
        let (_, _, root) = self.snapshot(args.doc)?;
        let root = root.unwrap_or_else(|| ".".into());
        let query = args.query.unwrap_or_default().to_lowercase();
        let mut found = mapper::material::library(&root);
        found.retain(|entry| {
            std::iter::once(&entry.name)
                .chain(std::iter::once(&entry.description))
                .chain(&entry.tags)
                .any(|text| text.to_lowercase().contains(&query))
        });
        let materials: Vec<_> = found
            .iter()
            .map(|entry| {
                json!({
                    "material": format!("{}{}", mapper::material::PREFIX, entry.name),
                    "tile_m": entry.tile,
                    "description": entry.description,
                    "tags": entry.tags,
                    "folder": entry.folder,
                })
            })
            .collect();
        let shown: Vec<String> = found
            .iter()
            .take(MOST)
            .map(|entry| entry.name.clone())
            .collect();
        let mut content = Vec::new();
        if args.thumbnails.unwrap_or(true) && !shown.is_empty() {
            let png = mapper::material::sheet(&root, &shown).map_err(problem)?;
            content.push(Content::image(STANDARD.encode(png), "image/png"));
        }
        let pictured = if content.is_empty() { 0 } else { shown.len() };
        let mut result = CallToolResult::success(content);
        result.structured_content = Some(json!({"materials": materials, "pictured": pictured}));
        Ok(result)
    }

    /// Run a read-only report a plugin serves, in the plugin's own terms
    /// (`plugin/report` picks one plugin's). The preinstalled city plugin's `roads` reports each road's length, tightest
    /// curve and steepest grade, intersections, problems, and the blocks the
    /// roads enclose, whose corners can be used as building footprints.
    /// `describe_op` lists the reports.
    #[tool]
    fn plugin_report(
        &self,
        Parameters(args): Parameters<PluginReport>,
    ) -> Result<CallToolResult, ErrorData> {
        let (project, heads, root) = self.snapshot(args.doc)?;
        let active = mapper::plugin::registry::for_folder(root.as_deref());
        let report = active.report(&args.report).ok_or_else(|| {
            let known: Vec<_> = active.reports().map(|r| r.decl.id.as_str()).collect();
            problem(format!(
                "no report `{}`; the reports are {}",
                args.report,
                known.join(", ")
            ))
        })?;
        let mut result = mapper::plugin::registry::with_active(active.clone(), || {
            mapper::script::run_report(&project, &report.source, &report.modules, &json!({}))
        })
        .map_err(problem)?;
        result["heads"] = json!(heads);
        Ok(CallToolResult::structured(result))
    }

    /// List the glTF models in the map's folder with their size in meters, as
    /// linked_prop `asset` paths. `min` and `max` are relative to the model's
    /// origin, so a prop resting on height h goes at y = h - min[1].
    #[tool]
    fn list_assets(
        &self,
        Parameters(args): Parameters<ListAssets>,
    ) -> Result<CallToolResult, ErrorData> {
        let (_, _, root) = self.snapshot(args.doc)?;
        let root =
            root.ok_or_else(|| problem("save the map first; assets sit beside it".into()))?;
        let (assets, truncated) =
            mapper::diagnostics::list_assets(&root, args.query.as_deref().unwrap_or(""));
        Ok(CallToolResult::structured(
            json!({"assets": assets, "truncated": truncated}),
        ))
    }

    /// Render a PNG of evaluated geometry, either auto-framed from a direction
    /// or in perspective from a camera. Linked models draw in their own colors
    /// with textures or a camera, otherwise in the identifying colors listed
    /// in the result. There are no shadows.
    #[tool]
    fn view_map(&self, Parameters(args): Parameters<ViewMap>) -> Result<CallToolResult, ErrorData> {
        let (project, heads, root) = self.snapshot(args.doc)?;
        let scope = args.scope.unwrap_or(MapGeometryScope::Visual);
        let width = args.width.unwrap_or(768);
        let height = args.height.unwrap_or(512);
        // Groups and kinds name entities as `entity_ids` does.
        let ids = if args.groups.is_some() || args.kinds.is_some() {
            let groups = args.groups.as_deref().unwrap_or_default();
            let kinds = args.kinds.as_deref().unwrap_or_default();
            let mut ids = args.entity_ids.clone().unwrap_or_default();
            for entity in project.entities.values().filter(|e| !e.hidden) {
                let grouped = entity.group.as_ref().is_some_and(|g| groups.contains(g));
                let kind = || {
                    serde_json::to_value(&entity.kind)
                        .ok()
                        .and_then(|k| k.get("type")?.as_str().map(str::to_owned))
                };
                if grouped || (!kinds.is_empty() && kind().is_some_and(|k| kinds.contains(&k))) {
                    ids.push(entity.id.clone());
                }
            }
            if ids.is_empty() {
                return Err(problem(
                    "no visible entity in those groups or of those kinds".into(),
                ));
            }
            Some(ids)
        } else {
            args.entity_ids.clone()
        };
        let lod = match (args.detail.unwrap_or_default(), &args.camera) {
            (ViewDetail::Full, _) => Lod::Full,
            (ViewDetail::Auto, Some(camera)) => Lod::From(camera.position),
            (ViewDetail::Auto, None) => Lod::Framed(width.max(height)),
        };
        let geometry =
            Geometry::evaluate_at(&project, root.as_deref(), scope.into(), ids.as_deref(), lod)
                .map_err(problem)?;
        let textures = args.textures.then(|| {
            (
                &project,
                root.as_deref().unwrap_or(std::path::Path::new(".")),
            )
        });
        let mut seen_from = args.camera;
        let camera = match (args.view, &mut seen_from) {
            (Some(direction), None) => Camera::Framed(direction.into()),
            (None, Some(camera)) => {
                if let Some(height) = camera.above_ground_m {
                    let [x, _, z] = camera.position;
                    let ground = mapper::diagnostics::ground_height(&project, x, z)
                        .map_err(problem)?
                        .ok_or_else(|| problem("no ground under the camera".into()))?;
                    camera.position[1] = ground + height;
                }
                Camera::Perspective(PerspectiveCamera {
                    position: camera.position,
                    target: camera.target,
                    fov_deg: camera.fov_deg.unwrap_or(60.),
                })
            }
            _ => return Err(problem("give either view or camera".into())),
        };
        let lighting = if args.map_light.unwrap_or(args.camera.is_some()) {
            Lighting::of(&project)
        } else {
            Lighting::default()
        };
        let models = root
            .as_deref()
            .filter(|_| args.textures || args.camera.is_some())
            .map(|root| (&project, root));
        let (png, colors) = view(
            &geometry,
            camera,
            lighting,
            width,
            height,
            textures,
            models,
            args.cut.map(Cut::from),
        )
        .map_err(problem)?;
        let mut result =
            CallToolResult::success(vec![Content::image(STANDARD.encode(png), "image/png")]);
        result.structured_content = Some(json!({
            "doc": args.doc,
            "heads": heads,
            "revision": project.revision,
            "view": args.view,
            "camera": seen_from,
            "scope": scope,
            "width": width,
            "height": height,
            "colors": colors,
            "unavailable": geometry.unavailable,
        }));
        Ok(result)
    }

    /// Intersect evaluated map surfaces and authored colliders with an axis-aligned plane.
    #[tool]
    fn section_map(
        &self,
        Parameters(args): Parameters<SectionMap>,
    ) -> Result<CallToolResult, ErrorData> {
        let (project, heads, root) = self.snapshot(args.doc)?;
        let axis = match args.axis {
            MapSectionAxis::X => SectionAxis::X,
            MapSectionAxis::Y => SectionAxis::Y,
            MapSectionAxis::Z => SectionAxis::Z,
        };
        let report = section_map(
            &project,
            root.as_deref(),
            SectionRequest {
                axis,
                at_m: args.at_m,
                entity_ids: args.entity_ids.as_deref(),
                include_colliders: args.include_colliders.unwrap_or(true),
                offset: args.offset.unwrap_or(0),
                limit: args.limit.unwrap_or(1024),
            },
        )
        .map_err(problem)?;
        Ok(CallToolResult::structured(json!({
            "doc": args.doc,
            "heads": heads,
            "revision": project.revision,
            "axis": args.axis,
            "at_m": args.at_m,
            "coordinates": axis.labels(),
            "section": report,
        })))
    }

    /// Estimate player route reachability using authored map geometry and explicit colliders.
    #[tool]
    fn check_route(
        &self,
        Parameters(args): Parameters<CheckRoute>,
    ) -> Result<CallToolResult, ErrorData> {
        let (project, heads, _) = self.snapshot(args.doc)?;
        let defaults = Agent::default();
        let route = WalkSpec {
            from: args.from.position(&project).map_err(problem)?,
            to: args.to.position(&project).map_err(problem)?,
            via: args
                .via
                .into_iter()
                .map(|point| point.position(&project))
                .collect::<Result<Vec<_>, _>>()
                .map_err(problem)?,
            agent: Some(Agent {
                radius: args.agent.radius_m.unwrap_or(defaults.radius),
                height: args.agent.height_m.unwrap_or(defaults.height),
                step: args.agent.step_m.unwrap_or(defaults.step),
                max_slope: args.agent.max_slope_deg.unwrap_or(defaults.max_slope),
            }),
            cell: args.cell_m,
            max_snap_m: Some(0.5),
        };
        let report = check_route(&project, route).map_err(problem)?;
        Ok(CallToolResult::structured(json!({
            "doc": args.doc,
            "heads": heads,
            "revision": project.revision,
            "route": report,
        })))
    }

    /// Check floor support and vertical clearance at visible spawn markers.
    #[tool]
    fn check_spawns(
        &self,
        Parameters(args): Parameters<CheckSpawns>,
    ) -> Result<CallToolResult, ErrorData> {
        let (project, heads, _) = self.snapshot(args.doc)?;
        let report = mapper::diagnostics::check_spawns(
            &project,
            args.marker_id.as_deref(),
            args.standing_height_m.unwrap_or(1.8),
            args.max_drop_m.unwrap_or(0.5),
        )
        .map_err(problem)?;
        Ok(CallToolResult::structured(json!({
            "doc": args.doc,
            "heads": heads,
            "revision": project.revision,
            "checks": report.checks,
            "unsupported_colliders": report.unsupported_colliders,
        })))
    }
}
