//! World settings: sky, atmosphere, sun path and planet.

use super::*;

/// Map-wide settings. Colors are sRGB in 0..=1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct World {
    /// Viewport and game background.
    pub clear_color: [f32; 3],
    /// Absent until one is added.
    pub atmosphere: Option<Atmosphere>,
}
impl Default for World {
    fn default() -> Self {
        Self {
            // Modeler's viewport gray, #22242a.
            clear_color: [34. / 255., 36. / 255., 42. / 255.],
            atmosphere: None,
        }
    }
}
/// Bevy's atmosphere. The sun is a directional light in the map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct Atmosphere {
    /// Which planet's air scatters the light.
    pub planet: Planet,
    /// Planet radius.
    pub radius_km: f32,
    /// Height of the air above the planet surface.
    pub height_km: f32,
    pub ground_albedo: [f32; 3],
    /// Brightness of the light the sky casts on the map.
    pub sky_light: f32,
    pub rendering: SkyRendering,
    /// Distance over which aerial haze is computed.
    pub haze_km: f32,
    pub sky_samples: u32,
    /// What the air is made of. Absent: the planet preset's own.
    pub air: Option<Air>,
    /// Where the sun stands. Setting it aims the map's sun light.
    pub sun: Option<SunPath>,
}
/// Air that works for any body. Thickness is optical depth straight up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Air {
    /// Light the gas scatters, strongest channel at full.
    pub gas_color: [f32; 3],
    pub gas_thickness: f32,
    pub gas_scale_height_km: f32,
    /// Share of the light dust and haze scatter rather than absorb.
    pub dust_color: [f32; 3],
    pub dust_thickness: f32,
    pub dust_scale_height_km: f32,
    /// Dust's forward scattering, -1 to 1.
    pub dust_forward: f32,
    /// Light an upper layer absorbs, as ozone does.
    pub absorber_color: [f32; 3],
    pub absorber_thickness: f32,
}
impl Air {
    /// Values close to the planet preset, as a starting point for editing.
    /// Earth's reproduce it; the others approximate it.
    pub fn preset(planet: Planet) -> Self {
        let air = |gas_color,
                   gas_thickness,
                   gas_scale_height_km,
                   dust: ([f32; 3], f32, f32, f32),
                   absorber_color,
                   absorber_thickness| Self {
            gas_color,
            gas_thickness,
            gas_scale_height_km,
            dust_color: dust.0,
            dust_thickness: dust.1,
            dust_scale_height_km: dust.2,
            dust_forward: dust.3,
            absorber_color,
            absorber_thickness,
        };
        let blue = [0.45, 0.67, 1.];
        let ozone = [0.62, 1., 0.24];
        match planet {
            Planet::Earth | Planet::Custom => {
                air(blue, 0.44, 13.3, ([0.955; 3], 0.009, 2., 0.8), ozone, 0.028)
            }
            Planet::HazyEarth => air(blue, 0.44, 13.3, ([0.955; 3], 0.071, 2., 0.8), ozone, 0.028),
            Planet::Mars => air(
                [0.8, 0.86, 1.],
                0.004,
                11.,
                ([0.99, 0.93, 0.85], 0.5, 11., 0.7),
                ozone,
                0.,
            ),
            Planet::Venus => air(
                blue,
                0.53,
                15.9,
                ([0.99, 0.91, 0.69], 0.55, 15.9, 0.7),
                ozone,
                0.,
            ),
            Planet::Titan => air(
                blue,
                1.65,
                50.,
                ([0.97, 0.84, 0.58], 0.45, 50., 0.7),
                ozone,
                0.,
            ),
        }
    }
}
/// The sun's place in the sky, in angles so any body reads the same. North
/// is -Z and east is +X until `north_deg` turns them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct SunPath {
    /// The body's turn from local noon, -180 to 180.
    pub rotation_deg: f32,
    /// Position in the orbit from the spring equinox, 0 to 360.
    pub orbit_deg: f32,
    pub latitude_deg: f32,
    /// 0 to 180; past 90 the body spins backwards.
    pub axial_tilt_deg: f32,
    /// Turns north clockwise as seen from above.
    pub north_deg: f32,
    /// Apparent diameter of the sun.
    pub size_deg: f32,
    pub illuminance_lx: f32,
}
impl Default for SunPath {
    fn default() -> Self {
        Self::preset(Planet::Earth)
    }
}
impl SunPath {
    pub fn preset(planet: Planet) -> Self {
        let (axial_tilt_deg, size_deg) = match planet {
            Planet::Earth | Planet::HazyEarth | Planet::Custom => (23.4, 0.533),
            Planet::Mars => (25.2, 0.35),
            Planet::Venus => (177.4, 0.74),
            Planet::Titan => (26.7, 0.056),
        };
        Self {
            rotation_deg: -30.,
            orbit_deg: 90.,
            latitude_deg: 45.,
            axial_tilt_deg,
            north_deg: 0.,
            size_deg,
            // Bevy's raw sunlight, which its atmosphere expects.
            illuminance_lx: 130_000.,
        }
    }
    /// Unit vector from the ground to the sun, in map axes.
    pub fn direction(&self) -> [f32; 3] {
        let declination =
            (self.axial_tilt_deg.to_radians().sin() * self.orbit_deg.to_radians().sin()).asin();
        let (sin_d, cos_d) = declination.sin_cos();
        let (sin_lat, cos_lat) = self.latitude_deg.to_radians().sin_cos();
        let (sin_h, cos_h) = self.rotation_deg.to_radians().sin_cos();
        let east = -cos_d * sin_h;
        let north = cos_lat * sin_d - sin_lat * cos_d * cos_h;
        let up = sin_lat * sin_d + cos_lat * cos_d * cos_h;
        let (sin_n, cos_n) = self.north_deg.to_radians().sin_cos();
        [
            east * cos_n + north * sin_n,
            up,
            east * sin_n - north * cos_n,
        ]
    }
    /// Degrees above the horizon; negative once the sun has set.
    pub fn elevation_deg(&self) -> f32 {
        self.direction()[1].clamp(-1., 1.).asin().to_degrees()
    }
    /// XYZ Euler rotation that points a directional light's -Z away from the sun.
    pub fn light_rotation(&self) -> [f32; 3] {
        let [x, y, z] = self.direction().map(|v| -v);
        [y.atan2(-z), (-x).clamp(-1., 1.).asin(), 0.]
    }
    /// Aim the map's sun: the directional light named "Sun", else the first.
    pub fn aim(&self, entities: &mut BTreeMap<EntityId, Entity>) {
        let id = Self::target(entities);
        if let Some(entity) = id.and_then(|id| entities.get_mut(&id)) {
            entity.transform.rotation = self.light_rotation();
            if let EntityKind::Light { intensity, .. } = &mut entity.kind {
                *intensity = self.illuminance_lx;
            }
            entity.revision += 1;
        }
    }

    /// The light a sun path drives: the directional light named "Sun", else the first.
    pub fn target(entities: &BTreeMap<EntityId, Entity>) -> Option<EntityId> {
        let directional = |entity: &Entity| {
            matches!(
                entity.kind,
                EntityKind::Light {
                    light_type: LightType::Directional,
                    ..
                }
            )
        };
        entities
            .values()
            .find(|e| directional(e) && e.name == "Sun")
            .or_else(|| entities.values().find(|e| directional(e)))
            .map(|e| e.id.clone())
    }
}
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Planet {
    #[default]
    Earth,
    HazyEarth,
    Mars,
    Venus,
    Titan,
    /// Starts as Earth, for air of your own.
    Custom,
}
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SkyRendering {
    #[default]
    Lookup,
    Raymarched,
}
impl Atmosphere {
    /// The starting values for a planet. Earth and Mars match Bevy's presets.
    pub fn preset(planet: Planet) -> Self {
        let (radius_km, height_km, albedo) = match planet {
            Planet::Earth | Planet::HazyEarth | Planet::Custom => (6360., 100., 0.3),
            Planet::Mars => (3389.5, 120., 0.1),
            Planet::Venus => (6051.8, 100., 0.15),
            Planet::Titan => (2574.7, 300., 0.2),
        };
        Self {
            planet,
            radius_km,
            height_km,
            ground_albedo: [albedo; 3],
            sky_light: 1.,
            rendering: SkyRendering::Lookup,
            haze_km: 32.,
            sky_samples: 16,
            air: (planet == Planet::Custom).then(|| Air::preset(planet)),
            sun: None,
        }
    }
}
impl Default for Atmosphere {
    fn default() -> Self {
        Self::preset(Planet::Earth)
    }
}
impl World {
    pub fn validate(&self) -> Result<(), Error> {
        let unit = |color: &[f32; 3]| color.iter().all(|v| (0. ..=1.).contains(v));
        if !unit(&self.clear_color) {
            return Err(Error::Invalid("world colors must be in 0..=1".into()));
        }
        let Some(air) = &self.atmosphere else {
            return Ok(());
        };
        let positive = [air.radius_km, air.height_km, air.haze_km];
        if !unit(&air.ground_albedo)
            || positive.iter().any(|v| !v.is_finite() || *v <= 0.)
            || !air.sky_light.is_finite()
            || air.sky_light < 0.
            || !(1..=256).contains(&air.sky_samples)
        {
            return Err(Error::Invalid(
                "atmosphere colors must be in 0..=1, distances positive, sky_light non-negative and sky_samples 1 to 256".into(),
            ));
        }
        if let Some(a) = &air.air {
            let depths = [a.gas_thickness, a.dust_thickness, a.absorber_thickness];
            let heights = [a.gas_scale_height_km, a.dust_scale_height_km];
            if ![a.gas_color, a.dust_color, a.absorber_color]
                .iter()
                .all(unit)
                || depths.iter().any(|v| !v.is_finite() || *v < 0.)
                || heights.iter().any(|v| !v.is_finite() || *v <= 0.)
                || !(-0.99..=0.99).contains(&a.dust_forward)
            {
                return Err(Error::Invalid(
                    "air colors must be in 0..=1, thickness non-negative, scale heights positive and dust_forward within -0.99..=0.99".into(),
                ));
            }
        }
        if let Some(sun) = &air.sun
            && (!sun.direction().iter().all(|v| v.is_finite())
                || !(-90. ..=90.).contains(&sun.latitude_deg)
                || !(0. ..=180.).contains(&sun.axial_tilt_deg)
                || !(0. ..=180.).contains(&sun.size_deg)
                || !sun.illuminance_lx.is_finite()
                || sun.illuminance_lx < 0.)
        {
            return Err(Error::Invalid(
                "sun latitude must be -90..=90, axial tilt 0..=180, size 0..=180 and illuminance non-negative".into(),
            ));
        }
        Ok(())
    }
}
