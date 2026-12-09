//! The World tab: sun, sky, atmosphere and clear colour.

use super::*;

#[derive(Component, Clone, Copy)]
pub(super) enum WorldNumber {
    Radius,
    Height,
    SkyLight,
    Haze,
    Samples,
    GasThickness,
    GasHeight,
    DustThickness,
    DustHeight,
    Forward,
    AbsorberThickness,
    Latitude,
    Tilt,
    North,
    SunSize,
    Sunlight,
}

#[derive(Component, Clone, Copy)]
pub(super) enum WorldColor {
    Clear,
    Albedo,
    Gas,
    Dust,
    Absorber,
}

/// A sun slider, with the readout that follows it.
#[derive(Component, Clone, Copy)]
pub(super) struct SunSlider {
    pub(super) orbit: bool,
    pub(super) readout: Entity,
    pub(super) elevation: Entity,
}

pub(super) fn world_row(parent: &mut ChildSpawnerCommands, theme: &Theme, label: &str) -> Entity {
    let mut field = Entity::PLACEHOLDER;
    parent
        .spawn(Node {
            min_height: px(30),
            flex_shrink: 0.,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        })
        .with_children(|row| {
            text(row, label, 12., theme.fg);
            field = row
                .spawn(Node {
                    width: percent(46),
                    height: px(26),
                    ..default()
                })
                .id();
        });
    field
}

/// A colour field: the swatch fills the field and opens its sliders.
pub(super) fn color_field(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    label: &str,
    which: WorldColor,
    value: [f32; 3],
) {
    let field = world_row(parent, theme, label);
    let color = Color::srgb(value[0], value[1], value[2]);
    parent
        .commands()
        .spawn((
            ds::color_input(color),
            which,
            AccessibleLabel(label.into()),
            ChildOf(field),
        ))
        .observe(world_color_changed);
}

pub(super) fn world_color_changed(
    change: On<ValueChange<Color>>,
    fields: Query<&WorldColor>,
    session: Res<Session>,
    mut view: ResMut<View>,
    mut clear: ResMut<ClearColor>,
    mut commands: Commands,
) {
    let Ok(which) = fields.get(change.source) else {
        return;
    };
    // World colors are opaque; the picker's alpha slider has no meaning here.
    let value = change.value.with_alpha(1.);
    commands.entity(change.source).insert(ds::ColorInput(value));
    if matches!(which, WorldColor::Clear) {
        clear.0 = value;
    }
    if !change.is_final {
        return;
    }
    let Ok(mut workspace) = session.0.lock() else {
        return;
    };
    let color = value.to_srgba();
    let color = [color.red, color.green, color.blue].map(|v| v.clamp(0., 1.));
    let mut world = workspace.editor.project.world.clone();
    match which {
        WorldColor::Clear => world.clear_color = color,
        WorldColor::Albedo => {
            if let Some(air) = &mut world.atmosphere {
                air.ground_albedo = color;
            }
        }
        WorldColor::Gas | WorldColor::Dust | WorldColor::Absorber => {
            if let Some(atmosphere) = &mut world.atmosphere {
                let air = own_air(atmosphere);
                *match which {
                    WorldColor::Gas => &mut air.gas_color,
                    WorldColor::Dust => &mut air.dust_color,
                    _ => &mut air.absorber_color,
                } = color;
            }
        }
    }
    // Rebuilding the panel would close the open picker.
    let current = view.ui_generation == Some(workspace.generation);
    if let Err(error) = workspace.set_world("You".into(), world) {
        view.status = error;
        view.scene_revision = None;
    } else if current {
        view.ui_generation = Some(workspace.generation);
    }
}

/// The map's own air, copied from its preset the first time it is edited.
pub(super) fn own_air(atmosphere: &mut mapper::Atmosphere) -> &mut mapper::Air {
    let planet = atmosphere.planet;
    atmosphere
        .air
        .get_or_insert_with(|| mapper::Air::preset(planet))
}

pub(super) fn sun_path(atmosphere: &mapper::Atmosphere) -> mapper::SunPath {
    atmosphere
        .sun
        .clone()
        .unwrap_or_else(|| mapper::SunPath::preset(atmosphere.planet))
}

pub(super) fn rotation_readout(degrees: f32) -> String {
    if degrees == 0. {
        "Noon".into()
    } else {
        format!("{degrees:+.0}° from noon")
    }
}

pub(super) fn elevation_readout(path: &mapper::SunPath) -> String {
    let angle = path.elevation_deg().round();
    let side = if angle > 0. { "above" } else { "below" };
    format!("Sun {:.0}° {side} the horizon", angle.abs())
}

pub(super) fn slider_text(content: impl Into<String>, color: Color) -> impl Bundle {
    (
        Text::new(content),
        SharedText,
        TextFont {
            font_size: FontSize::Px(12.),
            ..default()
        },
        TextColor(color),
    )
}

pub(super) fn sun_slider_changed(
    change: On<ValueChange<f32>>,
    sliders: Query<&SunSlider>,
    session: Res<Session>,
    mut view: ResMut<View>,
    mut texts: Query<&mut Text>,
    mut commands: Commands,
    mut lights: Query<(&MapDraw, &mut Transform, &mut DirectionalLight), With<LightDraw>>,
) {
    let Ok(slider) = sliders.get(change.source) else {
        return;
    };
    let value = change.value.round();
    commands.entity(change.source).insert(SliderValue(value));
    let Ok(mut workspace) = session.0.lock() else {
        return;
    };
    let mut world = workspace.editor.project.world.clone();
    let Some(atmosphere) = &mut world.atmosphere else {
        return;
    };
    let mut path = sun_path(atmosphere);
    if slider.orbit {
        path.orbit_deg = value;
    } else {
        path.rotation_deg = value;
    }
    if let Ok(mut text) = texts.get_mut(slider.readout) {
        text.0 = if slider.orbit {
            format!("{value:.0}°")
        } else {
            rotation_readout(value)
        };
    }
    if let Ok(mut text) = texts.get_mut(slider.elevation) {
        text.0 = elevation_readout(&path);
    }
    // Move the drawn sun as the handle moves; the sky follows it. The map
    // itself changes on release, so a whole drag is one undo step.
    if let Some(id) = mapper::SunPath::target(&workspace.editor.project.entities) {
        let [x, y, z] = path.light_rotation();
        for (draw, mut transform, mut light) in &mut lights {
            if draw.0.as_ref() == Some(&id) {
                transform.rotation = Quat::from_euler(EulerRot::XYZ, x, y, z);
                light.illuminance = path.illuminance_lx;
            }
        }
    }
    if !change.is_final {
        return;
    }
    atmosphere.sun = Some(path);
    // Rebuilding the panel would drop the slider's keyboard focus.
    let current = view.ui_generation == Some(workspace.generation);
    if let Err(error) = workspace.set_world("You".into(), world) {
        view.status = error;
    } else if current {
        view.ui_generation = Some(workspace.generation);
    }
}

pub(super) fn world_panel(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    view: &View,
    world: &mapper::World,
    sunlit: bool,
) {
    text(parent, "BACKGROUND", 11., ds::DIM);
    color_field(
        parent,
        theme,
        "Clear color",
        WorldColor::Clear,
        world.clear_color,
    );
    let Some(air) = &world.atmosphere else {
        text(parent, "ATMOSPHERE", 11., ds::DIM);
        parent.spawn(column()).with_children(|anchor| {
            let menu = DesktopMenu::Atmosphere;
            button(
                anchor,
                theme,
                "Add atmosphere",
                Action::Menu(menu),
                view.menu == Some(menu),
            );
            if view.menu == Some(menu) {
                let choices = [
                    ("Earth", ds::Icon::Sphere, Planet::Earth),
                    ("Hazy Earth", ds::Icon::Sphere, Planet::HazyEarth),
                    ("Mars", ds::Icon::CircleDot, Planet::Mars),
                    ("Venus", ds::Icon::CircleDot, Planet::Venus),
                    ("Titan", ds::Icon::CircleDot, Planet::Titan),
                    ("Custom", ds::Icon::Plus, Planet::Custom),
                ]
                .map(|(label, icon, planet)| MenuEntry {
                    icon: Some(icon),
                    ..MenuEntry::new(label, Action::AddAtmosphere(planet))
                });
                menu_popup(
                    anchor,
                    theme,
                    choices.into(),
                    px(ds::ROW_H + 5.),
                    px(0),
                    156.,
                );
            }
        });
        return;
    };
    parent
        .spawn(Node {
            flex_shrink: 0.,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        })
        .with_children(|row| {
            text(row, "ATMOSPHERE", 11., ds::DIM);
            button(
                row,
                theme,
                "Remove atmosphere",
                Action::RemoveAtmosphere,
                false,
            );
        });
    let number = |parent: &mut ChildSpawnerCommands, label: &str, which, value: String| {
        let field = world_row(parent, theme, label);
        parent.commands().spawn((
            ChildOf(field),
            which,
            ds::text_field(),
            EditableText::new(&value),
            TextFont {
                font_size: FontSize::Px(12.),
                ..default()
            },
            TextColor(theme.fg),
            AccessibleLabel(label.into()),
            Node {
                width: percent(100),
                height: percent(100),
                padding: UiRect::all(px(5)),
                border_radius: BorderRadius::all(px(ds::RADIUS)),
                ..default()
            },
            BackgroundColor(theme.field),
        ));
    };
    if sunlit {
        let path = sun_path(air);
        text(parent, "SUN", 11., ds::DIM);
        // Spawned now so the sliders can update it; placed below them.
        let elevation = parent.commands().spawn_empty().id();
        for (label, orbit, value, start, end) in [
            ("Rotation", false, path.rotation_deg, -180., 180.),
            ("Orbit", true, path.orbit_deg, 0., 360.),
        ] {
            let shown = if orbit {
                format!("{value:.0}°")
            } else {
                rotation_readout(value)
            };
            let (slider, readout) = ds::slider(
                parent,
                slider_text(label, theme.fg),
                slider_text(shown, ds::DIM),
                value,
                start,
                end,
            );
            parent
                .commands()
                .entity(slider)
                .insert((
                    SunSlider {
                        orbit,
                        readout,
                        elevation,
                    },
                    AccessibleLabel(label.into()),
                ))
                .observe(sun_slider_changed);
        }
        let panel = parent.target_entity();
        parent.commands().entity(elevation).insert((
            slider_text(elevation_readout(&path), ds::DIM),
            ChildOf(panel),
        ));
        button(
            parent,
            theme,
            "Location",
            Action::ToggleLocation,
            view.locating,
        );
        if view.locating {
            for (label, which, value) in [
                ("Latitude (°)", WorldNumber::Latitude, path.latitude_deg),
                ("Axial tilt (°)", WorldNumber::Tilt, path.axial_tilt_deg),
                ("North (°)", WorldNumber::North, path.north_deg),
                ("Sun size (°)", WorldNumber::SunSize, path.size_deg),
                ("Sunlight (lx)", WorldNumber::Sunlight, path.illuminance_lx),
            ] {
                number(parent, label, which, value.to_string());
            }
        }
    } else {
        button(parent, theme, "Add sun", Action::AddSun, false);
    }
    text(parent, "BODY", 11., ds::DIM);
    number(
        parent,
        "Radius (km)",
        WorldNumber::Radius,
        air.radius_km.to_string(),
    );
    number(
        parent,
        "Height (km)",
        WorldNumber::Height,
        air.height_km.to_string(),
    );
    color_field(
        parent,
        theme,
        "Ground albedo",
        WorldColor::Albedo,
        air.ground_albedo,
    );
    number(
        parent,
        "Sky light",
        WorldNumber::SkyLight,
        air.sky_light.to_string(),
    );
    let values = air
        .air
        .clone()
        .unwrap_or_else(|| mapper::Air::preset(air.planet));
    text(parent, "GAS", 11., ds::DIM);
    color_field(parent, theme, "Color", WorldColor::Gas, values.gas_color);
    for (label, which, value) in [
        ("Thickness", WorldNumber::GasThickness, values.gas_thickness),
        (
            "Scale height (km)",
            WorldNumber::GasHeight,
            values.gas_scale_height_km,
        ),
    ] {
        number(parent, label, which, value.to_string());
    }
    text(parent, "DUST AND HAZE", 11., ds::DIM);
    color_field(parent, theme, "Color", WorldColor::Dust, values.dust_color);
    for (label, which, value) in [
        (
            "Thickness",
            WorldNumber::DustThickness,
            values.dust_thickness,
        ),
        (
            "Scale height (km)",
            WorldNumber::DustHeight,
            values.dust_scale_height_km,
        ),
        ("Forward scatter", WorldNumber::Forward, values.dust_forward),
    ] {
        number(parent, label, which, value.to_string());
    }
    text(parent, "ABSORPTION", 11., ds::DIM);
    color_field(
        parent,
        theme,
        "Color",
        WorldColor::Absorber,
        values.absorber_color,
    );
    number(
        parent,
        "Thickness",
        WorldNumber::AbsorberThickness,
        values.absorber_thickness.to_string(),
    );
    text(parent, "RENDERING", 11., ds::DIM);
    let field = world_row(parent, theme, "Rendering");
    parent.commands().entity(field).with_children(|anchor| {
        let menu = DesktopMenu::SkyRendering;
        let choices = [
            ("Lookup", SkyRendering::Lookup),
            ("Ray marched", SkyRendering::Raymarched),
        ];
        let current = choices
            .iter()
            .find(|(_, value)| *value == air.rendering)
            .map_or("Lookup", |(label, _)| label);
        button(
            anchor,
            theme,
            current,
            Action::Menu(menu),
            view.menu == Some(menu),
        );
        if view.menu == Some(menu) {
            let entries = choices.map(|(label, value)| MenuEntry {
                selected: value == air.rendering,
                ..MenuEntry::new(label, Action::SetSkyRendering(value))
            });
            menu_popup(anchor, theme, entries.into(), px(30), px(0), 120.);
        }
    });
    number(
        parent,
        "Haze (km)",
        WorldNumber::Haze,
        air.haze_km.to_string(),
    );
    number(
        parent,
        "Sky samples",
        WorldNumber::Samples,
        air.sky_samples.to_string(),
    );
    text(parent, "Shown in Lit shading.", 11., ds::DIM);
}

pub(super) fn commit_world_field(
    keys: Res<ButtonInput<KeyCode>>,
    mut focus: ResMut<InputFocus>,
    inputs: Query<(&WorldNumber, &EditableText)>,
    session: Res<Session>,
    mut view: ResMut<View>,
) {
    let Some((field, input)) = focus.get().and_then(|id| inputs.get(id).ok()) else {
        return;
    };
    if !keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]) {
        return;
    }
    let Ok(value) = input.value().to_string().trim().parse::<f32>() else {
        view.status = "Enter a number".into();
        return;
    };
    let Ok(mut workspace) = session.0.lock() else {
        return;
    };
    let mut world = workspace.editor.project.world.clone();
    let Some(air) = &mut world.atmosphere else {
        return;
    };
    match field {
        WorldNumber::Radius => air.radius_km = value,
        WorldNumber::Height => air.height_km = value,
        WorldNumber::SkyLight => air.sky_light = value,
        WorldNumber::Haze => air.haze_km = value,
        WorldNumber::Samples => air.sky_samples = value.round().max(0.) as u32,
        WorldNumber::GasThickness => own_air(air).gas_thickness = value,
        WorldNumber::GasHeight => own_air(air).gas_scale_height_km = value,
        WorldNumber::DustThickness => own_air(air).dust_thickness = value,
        WorldNumber::DustHeight => own_air(air).dust_scale_height_km = value,
        WorldNumber::Forward => own_air(air).dust_forward = value,
        WorldNumber::AbsorberThickness => own_air(air).absorber_thickness = value,
        WorldNumber::Latitude
        | WorldNumber::Tilt
        | WorldNumber::North
        | WorldNumber::SunSize
        | WorldNumber::Sunlight => {
            let mut path = sun_path(air);
            match field {
                WorldNumber::Latitude => path.latitude_deg = value,
                WorldNumber::Tilt => path.axial_tilt_deg = value,
                WorldNumber::North => path.north_deg = value,
                WorldNumber::SunSize => path.size_deg = value,
                _ => path.illuminance_lx = value,
            }
            air.sun = Some(path);
        }
    }
    if let Err(error) = workspace.set_world("You".into(), world) {
        view.status = error;
    }
    focus.clear();
    view.ui_generation = None;
}

/// Bevy's Mars medium takes its dust phase from a texture Bevy does not ship.
/// This stands in for it: Henyey-Greenstein lobes that peak more sharply in
/// blue, which gives Mars its blue sunsets.
pub(super) fn mars_medium() -> ScatteringMedium {
    let phase = FunctionCurve::new(Interval::new(-1., 1.).unwrap_or(Interval::UNIT), |cos| {
        let lobe = |g: f32| {
            let base = 1. + g * g - 2. * g * cos;
            (1. - g * g) / (4. * std::f32::consts::PI * base * base.sqrt())
        };
        LinearRgba::rgb(lobe(0.65), lobe(0.70), lobe(0.76))
    });
    // The image handle is replaced by the curve before it is ever loaded.
    let mut medium = ScatteringMedium::mars(256, 256, Handle::default());
    for term in &mut medium.terms {
        if matches!(term.phase, PhaseFunction::ChromaticTexture(_)) {
            term.phase = PhaseFunction::from_chromatic_curve(phase.clone());
        }
    }
    medium
}

/// How a planet's air scatters light. Hazy Earth, Venus and Titan are not
/// Bevy presets; their coefficients are chosen for the look, not measured.
pub(super) fn medium(planet: Planet) -> ScatteringMedium {
    match planet {
        Planet::Earth | Planet::Custom => ScatteringMedium::default(),
        Planet::HazyEarth => {
            let mut medium = ScatteringMedium::default();
            // Thicken the aerosol term.
            if let Some(haze) = medium.terms.get_mut(1) {
                haze.scattering *= 8.;
                haze.absorption *= 8.;
            }
            medium
        }
        Planet::Mars => mars_medium(),
        Planet::Venus => thick_medium(
            15.9 / 100.,
            Vec3::new(3.0e-5, 2.6e-5, 1.8e-5),
            Vec3::new(1.0e-6, 6.0e-6, 2.4e-5),
        ),
        Planet::Titan => thick_medium(
            50. / 300.,
            Vec3::new(7.0e-6, 5.0e-6, 3.0e-6),
            Vec3::new(5.0e-7, 2.5e-6, 7.0e-6),
        ),
    }
}

/// A gas layer under a forward-scattering haze that swallows blue.
pub(super) fn thick_medium(scale: f32, scattering: Vec3, absorption: Vec3) -> ScatteringMedium {
    let term = |absorption, scattering, phase| ScatteringTerm {
        absorption,
        scattering,
        falloff: Falloff::Exponential { scale },
        phase,
    };
    ScatteringMedium::new(
        256,
        256,
        [
            term(
                Vec3::ZERO,
                Vec3::new(5.8e-6, 1.35e-5, 3.31e-5),
                PhaseFunction::Rayleigh,
            ),
            term(
                absorption,
                scattering,
                PhaseFunction::Mie { asymmetry: 0.7 },
            ),
        ],
    )
}

/// The medium for air of the map's own, in a body `height_km` tall.
pub(super) fn own_medium(air: &mapper::Air, height_km: f32) -> ScatteringMedium {
    let linear = |[r, g, b]: [f32; 3]| {
        let color = Color::srgb(r, g, b).to_linear();
        Vec3::new(color.red, color.green, color.blue)
    };
    // Optical depth straight up becomes a ground coefficient per meter.
    let ground = |thickness: f32, depth_km: f32| thickness / (depth_km * 1000.);
    let exponential = |scale_km: f32| Falloff::Exponential {
        scale: scale_km / height_km,
    };
    let gas = ground(air.gas_thickness, air.gas_scale_height_km);
    let dust = ground(air.dust_thickness, air.dust_scale_height_km);
    ScatteringMedium::new(
        256,
        256,
        [
            ScatteringTerm {
                absorption: Vec3::ZERO,
                scattering: linear(air.gas_color) * gas,
                falloff: exponential(air.gas_scale_height_km),
                phase: PhaseFunction::Rayleigh,
            },
            ScatteringTerm {
                absorption: (Vec3::ONE - linear(air.dust_color)) * dust,
                scattering: linear(air.dust_color) * dust,
                falloff: exponential(air.dust_scale_height_km),
                phase: PhaseFunction::Mie {
                    asymmetry: air.dust_forward,
                },
            },
            // An upper layer like Earth's ozone; its tent covers 0.15 of the height.
            ScatteringTerm {
                absorption: linear(air.absorber_color)
                    * ground(air.absorber_thickness, 0.15 * height_km),
                scattering: Vec3::ZERO,
                falloff: Falloff::Tent {
                    center: 0.75,
                    width: 0.3,
                },
                phase: PhaseFunction::Isotropic,
            },
        ],
    )
}

#[derive(Component)]
pub(super) struct WorldAtmosphere;

/// Apply the map's clear color, and its atmosphere while Lit shading shows
/// the map's own lights.
pub(super) fn sync_world(
    mut commands: Commands,
    session: Res<Session>,
    view: Res<View>,
    mut clear: ResMut<ClearColor>,
    mut media: ResMut<Assets<ScatteringMedium>>,
    cameras: Query<Entity, With<Camera3d>>,
    skies: Query<Entity, With<WorldAtmosphere>>,
    mut applied: Local<Option<(mapper::World, bool)>>,
) {
    let Ok(workspace) = session.0.lock() else {
        return;
    };
    let world = &workspace.editor.project.world;
    let lit = view.shading == Shading::Lit;
    if applied
        .as_ref()
        .is_some_and(|(w, l)| w == world && *l == lit)
    {
        return;
    }
    let Ok(camera) = cameras.single() else {
        return;
    };
    *applied = Some((world.clone(), lit));
    let [r, g, b] = world.clear_color;
    clear.0 = Color::srgb(r, g, b);
    for sky in &skies {
        commands.entity(sky).despawn();
    }
    let Some(air) = world.atmosphere.as_ref().filter(|_| lit) else {
        commands
            .entity(camera)
            .remove::<(AtmosphereSettings, AtmosphereEnvironmentMapLight)>()
            .insert(Exposure::default());
        return;
    };
    let radius = air.radius_km * 1000.;
    let [r, g, b] = air.ground_albedo;
    commands.spawn((
        WorldAtmosphere,
        Atmosphere {
            inner_radius: radius,
            outer_radius: radius + air.height_km * 1000.,
            ground_albedo: Vec3::new(r, g, b),
            medium: media.add(match &air.air {
                Some(own) => own_medium(own, air.height_km),
                None => medium(air.planet),
            }),
        },
        Transform::from_translation(Vec3::NEG_Y * radius),
    ));
    commands.entity(camera).insert((
        // The exposure of Bevy's atmosphere example.
        Exposure { ev100: 13. },
        AtmosphereSettings {
            aerial_view_lut_max_distance: air.haze_km * 1000.,
            sky_max_samples: air.sky_samples,
            sky_view_lut_samples: air.sky_samples,
            rendering_method: match air.rendering {
                SkyRendering::Lookup => AtmosphereMode::LookupTexture,
                SkyRendering::Raymarched => AtmosphereMode::Raymarched,
            },
            ..default()
        },
        AtmosphereEnvironmentMapLight {
            intensity: air.sky_light,
            ..default()
        },
    ));
}
