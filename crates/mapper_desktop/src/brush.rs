//! Brush drawing and dragging in the viewport.

use super::*;

pub(super) fn brush_basis(normal: Vec3) -> Option<(Vec3, Vec3, Vec3)> {
    let normal = normal.normalize_or_zero();
    if normal.length_squared() < 0.5 {
        return None;
    }
    let reference = if normal.dot(Vec3::X).abs() < 0.9 {
        Vec3::X
    } else {
        Vec3::Z
    };
    let u = (reference - normal * reference.dot(normal)).normalize();
    Some((normal, u, u.cross(normal).normalize()))
}

impl BrushDraft {
    fn dimensions(&self) -> Vec3 {
        let delta = self.end - self.start;
        Vec3::new(
            delta.dot(self.u).abs(),
            self.height.abs(),
            delta.dot(self.v).abs(),
        )
    }

    /// Pushing into a brush cuts it, anything else adds. `flip` reverses that.
    pub(super) fn cuts(&self) -> bool {
        let into = self.on_solid && self.extrusion_anchor.is_some() && self.height < 0.;
        into != self.flip
    }

    /// Center, rotation and size of the box. A negative height goes into the
    /// drawing surface. On axis-aligned faces the box stays unrotated, which
    /// cuts require.
    pub(super) fn solid(&self) -> (Vec3, Quat, Vec3) {
        let rise = self.normal * self.height;
        if self.normal.abs().max_element() > 0.999 {
            let low = self.start.min(self.end);
            let high = self.start.max(self.end);
            let (low, high) = (low.min(low + rise), high.max(high + rise));
            ((low + high) * 0.5, Quat::IDENTITY, high - low)
        } else {
            let rotation = Quat::from_mat3(&Mat3::from_cols(self.u, self.normal, self.v));
            let center = (self.start + self.end + rise) * 0.5;
            (center, rotation, self.dimensions())
        }
    }

    pub(super) fn lock_footprint(&mut self, cursor: Vec2) -> Result<(), &'static str> {
        if !self.numeric.is_empty() {
            let (width, depth) = self
                .numeric
                .split_once(',')
                .and_then(|(width, depth)| Some((brush_dimension(width)?, brush_dimension(depth)?)))
                .ok_or("Enter positive width and depth separated by a comma")?;
            let delta = self.end - self.start;
            self.end = self.start
                + self.u * width * delta.dot(self.u).signum()
                + self.v * depth * delta.dot(self.v).signum();
        }
        let dimensions = self.dimensions();
        if dimensions.x <= f32::EPSILON || dimensions.z <= f32::EPSILON {
            return Err("Choose a footprint with width and depth");
        }
        self.extrusion_anchor = Some(cursor);
        self.numeric.clear();
        Ok(())
    }
}

/// Whether `point` lies in an unrotated additive brush, the kind cuts apply to.
/// Make `cut` a child of the solid brush at `point`, in that brush's group.
pub(super) fn adopt(cut: &mut MapEntity, project: &mapper::Project, point: Vec3) {
    let Some(solid) = solid_at(project, point) else {
        return;
    };
    cut.group.clone_from(&solid.group);
    if let EntityKind::Brush { targets, .. } = &mut cut.kind {
        *targets = vec![solid.id.clone()];
    }
}

fn inside_solid(project: &mapper::Project, point: Vec3) -> bool {
    solid_at(project, point).is_some()
}

fn solid_at(project: &mapper::Project, point: Vec3) -> Option<&MapEntity> {
    project.entities.values().find(|entity| {
        let EntityKind::Brush {
            operation: BrushOperation::Add,
            size,
            ..
        } = &entity.kind
        else {
            return false;
        };
        let transform = &entity.transform;
        let half = Vec3::from_array(*size) * Vec3::from_array(transform.scale) * 0.5;
        let offset = point - Vec3::from_array(transform.translation);
        !entity.hidden && transform.rotation == [0.; 3] && offset.abs().cmple(half.abs()).all()
    })
}

pub(super) fn brush_dimension(input: &str) -> Option<f32> {
    let value = input.trim().parse::<f32>().ok()?;
    (value.is_finite() && value > 0.).then_some(value)
}

/// Signed extrusion along the face normal; negative goes into the surface.
pub(super) fn extrusion_height(pointer_delta: Vec2, projected_normal: Vec2, snap: bool) -> f32 {
    let screen_length_squared = projected_normal.length_squared();
    let mut height = if screen_length_squared >= 16. {
        pointer_delta.dot(projected_normal) / screen_length_squared
    } else {
        -pointer_delta.y * 0.02
    };
    let smallest = if snap {
        height = (height * 2.).round() * 0.5;
        0.5
    } else {
        0.1
    };
    if height.abs() >= smallest {
        height
    } else if height < 0. {
        -smallest
    } else {
        smallest
    }
}

/// The brush draft's dimensions line for the status bar, or "" with no draft.
pub(super) fn brush_text(view: &View) -> String {
    view.brush.as_ref().map_or_else(String::new, |draft| {
        let dimensions = draft.dimensions();
        let operation = if draft.cuts() { "Cut" } else { "Add" };
        let measurement = if draft.extrusion_anchor.is_some() {
            format!(
                "{:.2} × {:.2} m · Extrusion {:.2} m",
                dimensions.x, dimensions.z, draft.height
            )
        } else {
            format!("Footprint {:.2} × {:.2} m", dimensions.x, dimensions.z)
        };
        let measurement = format!("{operation} · C to switch · {measurement}");
        if draft.numeric.is_empty() {
            measurement
        } else {
            format!("{measurement} · {} ↵", draft.numeric)
        }
    })
}

/// Redraws the footer when the brush's dimensions line changes.
pub(super) fn update_brush_dimensions(mut view: ResMut<View>, mut shown: Local<String>) {
    let next = brush_text(&view);
    if *shown != next {
        *shown = next;
        view.redescribe = true;
    }
}

pub(super) fn place_drag(
    window: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    focus: Res<InputFocus>,
    editors: Query<(), With<EditableText>>,
    mut cast: MeshRayCast,
    parents: Query<&ChildOf>,
    drawings: Query<&MapDraw>,
    ui_hover: Query<&Hovered, With<Button>>,
    popovers: Query<(), With<Popover>>,
    session: Res<Session>,
    mut view: ResMut<View>,
) {
    if view.hovered.is_some() {
        view.hovered = None;
    }
    if focus.get().is_some_and(|entity| editors.contains(entity)) {
        return;
    }
    let (Ok(window), Ok((camera, transform))) = (window.single(), cameras.single()) else {
        return;
    };
    if (keys.just_pressed(KeyCode::Escape)
        || (mouse.just_pressed(MouseButton::Right) && view.brush.is_some()))
        && (view.brush.is_some() || view.drag.is_some() || view.pending_entity.is_some())
    {
        view.brush = None;
        view.pending_entity = None;
        view.drag = None;
        view.status = "Edit canceled".into();
        view.ui_generation = None;
        view.scene_revision = None;
        return;
    }
    if mouse.just_released(MouseButton::Left) {
        if let Some(drag) = view.drag.take() {
            if drag.offset != Vec3::ZERO || drag.value != 0. {
                view.scene_revision = None;
            }
            let still = drag.offset.length_squared() <= 0.00001 && drag.value.abs() <= 0.00001;
            // A click on a member of the selection, not a drag, picks it alone.
            if still && drag.mode == 0 && drag.axis == 3 && !drag.others.is_empty() {
                selection::set(&mut view, vec![drag.entity.id.clone()]);
            }
            if !still {
                let Ok(mut workspace) = session.0.lock() else {
                    return;
                };
                let changed = selection::dragged(&drag);
                let description = format!("Transformed {}", drag.entity.name);
                view.status.clear();
                if let Err(error) = workspace.edit_at(
                    drag.base,
                    "You".into(),
                    description,
                    changed
                        .into_iter()
                        .map(|entity| Command::Put { entity })
                        .collect(),
                ) {
                    view.status = error;
                }
                view.ui_generation = None;
            }
        }
    }
    let Some(cursor) = window.cursor_position() else {
        return;
    };
    if ui_hover.iter().any(|hovered| hovered.0) || !popovers.is_empty() {
        return;
    }
    if cursor.x < OUTLINE
        || cursor.x > window.width() - INSPECTOR
        || cursor.y < HEADER + 54.
        || cursor.y > window.height() - 28.
    {
        return;
    }
    let Ok(ray) = camera.viewport_to_world(transform, cursor) else {
        return;
    };
    let ray_settings = if view.shading == Shading::Wireframe {
        MeshRayCastSettings::default().with_visibility(RayCastVisibility::Any)
    } else {
        MeshRayCastSettings::default()
    };
    if view.tool == ObjectTool::Plugin {
        let hits = cast.cast_ray(ray, &ray_settings);
        let point = hits
            .first()
            .map(|(_, hit)| hit.point)
            .or_else(|| {
                ray.intersect_plane(Vec3::ZERO, InfinitePlane3d::new(Vec3::Y))
                    .map(|d| ray.get_point(d))
            })
            .map(|p| if view.snap { (p * 2.).round() * 0.5 } else { p });
        if mouse.just_pressed(MouseButton::Left) && view.plugin_active.is_some() {
            view.plugin_press = point;
        }
        if mouse.just_released(MouseButton::Left)
            && let Some(start) = view.plugin_press.take()
            && let Ok(mut workspace) = session.0.lock()
        {
            let end = point.unwrap_or(start);
            view.status = plugins::run_at(&mut workspace, &view, start, end).unwrap_or_else(|e| e);
            view.ui_generation = None;
        }
        return;
    }
    if view.tool == ObjectTool::Entity && view.pending_entity.is_some() {
        if mouse.just_pressed(MouseButton::Left) {
            let hits = cast.cast_ray(ray, &ray_settings);
            let point = hits.first().map(|(_, hit)| hit.point).or_else(|| {
                ray.intersect_plane(Vec3::ZERO, InfinitePlane3d::new(Vec3::Y))
                    .map(|d| ray.get_point(d))
            });
            if let (Some(point), Some(mut entity)) = (point, view.pending_entity.take()) {
                let point = if view.snap {
                    (point * 2.).round() * 0.5
                } else {
                    point
                };
                // Lights go above the clicked surface so they can light it.
                let lift = if matches!(entity.kind, EntityKind::Light { .. }) {
                    2.5
                } else {
                    0.
                };
                entity.transform.translation = (point + Vec3::Y * lift).to_array();
                let placed = entity.kind.clone();
                if let Ok(mut workspace) = session.0.lock() {
                    selection::set(&mut view, vec![entity.id.clone()]);
                    daylight_sun(&mut entity, &workspace.editor.project.world);
                    if let Err(error) = workspace.edit(
                        "You".into(),
                        format!("Added {}", entity.name),
                        vec![Command::Put { entity }],
                    ) {
                        view.status = error;
                    } else if !matches!(placed, EntityKind::LinkedProp { .. }) {
                        if let Err(error) = arm_entity(&mut view, &workspace) {
                            view.status = error;
                        }
                    }
                    view.ui_generation = None;
                }
            }
        }
        return;
    }
    if view.tool == ObjectTool::Brush {
        brush_tool(
            &mut view,
            &session,
            &mouse,
            &keys,
            &mut cast,
            &ray_settings,
            ray,
            cursor,
            camera,
            transform,
        );
        return;
    }
    if view.tool != ObjectTool::Transform {
        return;
    }
    let snap = view.snap;
    if let Some(drag) = &mut view.drag {
        if drag.mode == 0 && drag.axis < 3 {
            let original = Vec3::from_array(drag.entity.transform.translation);
            let direction = [Vec3::X, Vec3::Y, Vec3::Z][drag.axis];
            if let (Ok(a), Ok(b)) = (
                camera.world_to_viewport(transform, original),
                camera.world_to_viewport(transform, original + direction),
            ) {
                let vector = b - a;
                let amount = (cursor - drag.cursor).dot(vector) / vector.length_squared().max(16.);
                let amount = if snap {
                    (amount * 2.).round() * 0.5
                } else {
                    amount
                };
                let offset = direction * amount;
                if offset != drag.offset {
                    drag.offset = offset;
                    view.scene_revision = None;
                }
            }
            return;
        }
        if drag.mode != 0 {
            let amount = (cursor.x - drag.cursor.x - cursor.y + drag.cursor.y) * 0.01;
            let value = if drag.mode == 1 { amount } else { amount * 0.5 };
            if value != drag.value {
                drag.value = value;
                view.scene_revision = None;
            }
            return;
        }
        if let Some(distance) = ray.intersect_plane(drag.start, InfinitePlane3d::new(Vec3::Y)) {
            let hit = ray.get_point(distance);
            let original = Vec3::from_array(drag.entity.transform.translation);
            let movement = hit - drag.start;
            if movement.length_squared() < 0.0025 && drag.offset.length_squared() < 0.00001 {
                return;
            }
            let proposed = original + movement;
            let proposed = if snap {
                (proposed * 2.).round() * 0.5
            } else {
                proposed
            };
            let offset = (proposed - original).with_y(0.);
            if offset != drag.offset {
                drag.offset = offset;
                view.scene_revision = None;
            }
        }
        return;
    }
    // What a click here would select: the surface under the pointer, or a
    // light, which has no mesh of its own.
    let hit = cast
        .cast_ray(ray, &ray_settings)
        .iter()
        .find_map(|(hit, _)| {
            let mut current = *hit;
            loop {
                if let Ok(draw) = drawings.get(current) {
                    return draw.0.clone();
                }
                current = parents.get(current).ok()?.parent();
            }
        });
    let hit = session.0.lock().ok().and_then(|workspace| {
        let light = workspace.editor.project.entities.values().find(|entity| {
            matches!(entity.kind, EntityKind::Light { .. })
                && !entity.hidden
                && camera
                    .world_to_viewport(transform, Vec3::from_array(entity.transform.translation))
                    .is_ok_and(|point| point.distance(cursor) < 14.)
        });
        light.map(|entity| entity.id.clone()).or(hit)
    });
    view.hovered.clone_from(&hit);
    if !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    if let Some(id) = view.selected.clone() {
        if let Ok(mut workspace) = session.0.lock() {
            if let Some(entity) = workspace
                .editor
                .project
                .entities
                .get(&id)
                .filter(|entity| !entity.hidden)
                .cloned()
            {
                let pivot = selection::center(&view, &workspace.editor.project);
                let origin = pivot.unwrap_or(Vec3::from_array(entity.transform.translation));
                let scale = gizmo_scale(camera, transform, origin);
                let lines = gizmo_geometry(origin, scale, TRANSFORM_MODES);
                let mut best = None;
                let mut nearest = 10.;
                // Arrow and scale heads win at intersections with rotation rings.
                for line in lines.iter().filter(|line| line.mode != 1) {
                    if let Ok(point) = camera.world_to_viewport(transform, line.end) {
                        let distance = point.distance(cursor);
                        if distance < nearest {
                            nearest = distance;
                            best = Some((line.mode, line.axis));
                        }
                    }
                }
                if best.is_none() {
                    for line in &lines {
                        if let (Ok(a), Ok(b)) = (
                            camera.world_to_viewport(transform, line.start),
                            camera.world_to_viewport(transform, line.end),
                        ) {
                            let distance = point_segment_distance(cursor, a, b);
                            if distance < nearest {
                                nearest = distance;
                                best = Some((line.mode, line.axis));
                            }
                        }
                    }
                }
                if let Some((mode, axis)) = best {
                    let others =
                        selection::companions(&view, &workspace.editor.project, &entity.id);
                    view.drag = Some(Drag {
                        others,
                        pivot,
                        base: workspace.edit_base(),
                        entity,
                        start: origin,
                        offset: Vec3::ZERO,
                        mode,
                        axis,
                        cursor,
                        value: 0.,
                    });
                    return;
                }
            }
        }
    }
    let selected = selection::chosen(&view);
    let held = hit.as_ref().filter(|id| selected.contains(id));
    if let Some(id) = held.filter(|_| !view.additive && !view.single) {
        let Ok(mut workspace) = session.0.lock() else {
            return;
        };
        let others = selection::companions(&view, &workspace.editor.project, id);
        let pivot = selection::center(&view, &workspace.editor.project);
        let entities = &workspace.editor.project.entities;
        if let Some(entity) = entities.get(id).cloned() {
            let original = Vec3::from_array(entity.transform.translation);
            if let Some(distance) = ray.intersect_plane(original, InfinitePlane3d::new(Vec3::Y)) {
                view.drag = Some(Drag {
                    base: workspace.edit_base(),
                    entity,
                    others,
                    pivot,
                    start: ray.get_point(distance),
                    offset: Vec3::ZERO,
                    mode: 0,
                    axis: 3,
                    cursor,
                    value: 0.,
                });
            }
        }
        // Dragging keeps the whole selection, with the held object primary.
        let mut ids: Vec<_> = selected.iter().filter(|o| *o != id).cloned().collect();
        ids.push(id.clone());
        selection::set(&mut view, ids);
    } else if let Ok(workspace) = session.0.lock() {
        selection::click(&mut view, &workspace.editor.project, hit);
    }
    if view.menu.take().is_some() {
        view.ui_generation = None;
    }
}

/// The Brush tool: type a size, drag out a box, adjust it, confirm.
#[allow(clippy::too_many_arguments)]
fn brush_tool(
    view: &mut View,
    session: &Session,
    mouse: &ButtonInput<MouseButton>,
    keys: &ButtonInput<KeyCode>,
    cast: &mut MeshRayCast,
    ray_settings: &MeshRayCastSettings,
    ray: Ray3d,
    cursor: Vec2,
    camera: &Camera,
    transform: &GlobalTransform,
) {
    let snapping = view.snap;
    let existing = view.brush.clone();
    if let Some(mut draft) = existing {
        for (key, ch) in [
            (KeyCode::Digit0, '0'),
            (KeyCode::Digit1, '1'),
            (KeyCode::Digit2, '2'),
            (KeyCode::Digit3, '3'),
            (KeyCode::Digit4, '4'),
            (KeyCode::Digit5, '5'),
            (KeyCode::Digit6, '6'),
            (KeyCode::Digit7, '7'),
            (KeyCode::Digit8, '8'),
            (KeyCode::Digit9, '9'),
            (KeyCode::Period, '.'),
            (KeyCode::Minus, '-'),
            (KeyCode::NumpadSubtract, '-'),
            (KeyCode::Comma, ','),
            (KeyCode::Numpad0, '0'),
            (KeyCode::Numpad1, '1'),
            (KeyCode::Numpad2, '2'),
            (KeyCode::Numpad3, '3'),
            (KeyCode::Numpad4, '4'),
            (KeyCode::Numpad5, '5'),
            (KeyCode::Numpad6, '6'),
            (KeyCode::Numpad7, '7'),
            (KeyCode::Numpad8, '8'),
            (KeyCode::Numpad9, '9'),
            (KeyCode::NumpadDecimal, '.'),
        ] {
            if keys.just_pressed(key) {
                draft.numeric.push(ch);
                view.ui_generation = None;
            }
        }
        if keys.just_pressed(KeyCode::KeyC) {
            draft.flip = !draft.flip;
        }
        if keys.just_pressed(KeyCode::Backspace) {
            draft.numeric.pop();
            view.ui_generation = None;
        }
        if let Some(anchor) = draft.extrusion_anchor {
            let center = (draft.start + draft.end) * 0.5;
            let projected_normal = camera
                .world_to_viewport(transform, center)
                .and_then(|start| {
                    camera
                        .world_to_viewport(transform, center + draft.normal)
                        .map(|end| end - start)
                })
                .unwrap_or_default();
            draft.height = extrusion_height(cursor - anchor, projected_normal, snapping);
        } else {
            if let Some(distance) =
                ray.intersect_plane(draft.start, InfinitePlane3d::new(draft.normal))
            {
                let delta = ray.get_point(distance) - draft.start;
                let mut u = delta.dot(draft.u);
                let mut v = delta.dot(draft.v);
                if snapping {
                    u = (u * 2.).round() * 0.5;
                    v = (v * 2.).round() * 0.5;
                }
                draft.end = draft.start + draft.u * u + draft.v * v;
            }
        }
        if mouse.just_pressed(MouseButton::Left)
            || keys.just_pressed(KeyCode::Enter)
            || keys.just_pressed(KeyCode::NumpadEnter)
        {
            if draft.extrusion_anchor.is_none() {
                match draft.lock_footprint(cursor) {
                    Ok(()) => {
                        draft.height = 1.;
                        view.status.clear();
                    }
                    Err(error) => view.status = error.into(),
                }
                view.ui_generation = None;
            } else {
                if !draft.numeric.is_empty() {
                    let height = draft.numeric.trim().parse::<f32>().ok();
                    let Some(height) = height.filter(|h| h.is_finite() && *h != 0.) else {
                        view.status = "Enter a height; negative goes into the surface".into();
                        view.brush = Some(draft);
                        view.ui_generation = None;
                        return;
                    };
                    draft.height = height;
                }
                let (center, rotation, size) = draft.solid();
                let cut = draft.cuts();
                view.status.clear();
                let (rx, ry, rz) = rotation.to_euler(EulerRot::XYZ);
                if let Ok(mut workspace) = session.0.lock() {
                    let kind = AddKind::Brush;
                    if let Ok(mut entity) = new_object(kind) {
                        entity.transform.translation = center.to_array();
                        entity.transform.rotation = [rx, ry, rz];
                        if let EntityKind::Brush {
                            size: dimensions,
                            operation,
                            ..
                        } = &mut entity.kind
                        {
                            *dimensions = size.to_array();
                            if cut {
                                *operation = BrushOperation::Subtract;
                                entity.name = "Cut".into();
                            }
                        }
                        if cut {
                            adopt(&mut entity, &workspace.editor.project, center);
                        }
                        selection::set(view, vec![entity.id.clone()]);
                        if let Err(error) = workspace.edit(
                            "You".into(),
                            "Drew brush".into(),
                            vec![Command::Put { entity }],
                        ) {
                            view.status = error;
                        }
                    }
                }
                view.brush = None;
                view.ui_generation = None;
                return;
            }
        }
        view.brush = Some(draft);
    } else if mouse.just_pressed(MouseButton::Left) {
        let hits = cast.cast_ray(ray, &ray_settings);
        let surface = hits
            .first()
            .map(|(_, hit)| (hit.point, hit.normal))
            .or_else(|| {
                ray.intersect_plane(Vec3::ZERO, InfinitePlane3d::new(Vec3::Y))
                    .map(|d| (ray.get_point(d), Vec3::Y))
            });
        if let Some((point, normal)) = surface {
            let Some((normal, u, v)) = brush_basis(normal) else {
                return;
            };
            // Snap within the picked plane without moving the face anchor off it.
            let point = if snapping {
                let pu = point.dot(u);
                let pv = point.dot(v);
                point + u * ((pu * 2.).round() * 0.5 - pu) + v * ((pv * 2.).round() * 0.5 - pv)
            } else {
                point
            };
            let on_solid = session.0.lock().is_ok_and(|workspace| {
                inside_solid(&workspace.editor.project, point - normal * 0.01)
            });
            view.brush = Some(BrushDraft {
                on_solid,
                flip: false,
                start: point,
                end: point,
                normal,
                u,
                v,
                height: 0.,
                extrusion_anchor: None,
                numeric: String::new(),
            });
        }
    }
}
