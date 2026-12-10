//! The World tab: sun, sky, atmosphere and clear colour.

use super::*;

/// While a world value is dragged, the drawn sun follows the previewed sun
/// path; the sky follows it through `sync_world`. The map itself changes when
/// the value is let go, so a whole drag is one undo step.
pub(super) fn preview_sun(
    session: Res<Session>,
    view: Res<View>,
    mut lights: Query<(&MapDraw, &mut Transform, &mut DirectionalLight), With<LightDraw>>,
) {
    if !view.is_changed() {
        return;
    }
    let Some(atmosphere) = view
        .world_preview
        .as_ref()
        .and_then(|w| w.atmosphere.as_ref())
    else {
        return;
    };
    let Ok(workspace) = session.0.lock() else {
        return;
    };
    let Some(id) = mapper::SunPath::target(&workspace.editor.project.entities) else {
        return;
    };
    let path = atmosphere
        .sun
        .clone()
        .unwrap_or_else(|| mapper::SunPath::preset(atmosphere.planet));
    let [x, y, z] = path.light_rotation();
    for (draw, mut transform, mut light) in &mut lights {
        if draw.0.as_ref() == Some(&id) {
            transform.rotation = Quat::from_euler(EulerRot::XYZ, x, y, z);
            light.illuminance = path.illuminance_lx;
        }
    }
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
fn thick_medium(scale: f32, scattering: Vec3, absorption: Vec3) -> ScatteringMedium {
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
fn own_medium(air: &mapper::Air, height_km: f32) -> ScatteringMedium {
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
    // A dragged value shows at once.
    let world = view
        .world_preview
        .as_ref()
        .unwrap_or(&workspace.editor.project.world);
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
