//! Loads a Mapper export the way a game would and saves a top-down picture,
//! without opening a window.
//!
//! cargo run -p mapper_terrain --example snapshot -- map.mapper.glb out.png [meters]
//! or, for a perspective picture: ... out.png eye_x,y,z target_x,y,z
//!
//! Given the export's `.bsn` instead of its glb, it loads the scene file as a
//! game does (with `jackdaw_bsn`): an entity per part of the map and per copy
//! of a repeated piece, each spawning its glTF scene.
//!
//! Given a terrain's `.heights` instead, it draws them with continuous levels
//! of detail ([`TerrainLod`]).
//!
//! SNAPSHOT_TIME=1 draws at 2560x1440 and reports the mean time a frame took.
use bevy::{
    app::{AppExit, ScheduleRunnerPlugin},
    camera::{RenderTarget, ScalingMode},
    prelude::*,
    render::{
        render_resource::TextureFormat,
        view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
    },
    world_serialization::WorldAssetRoot,
};
use mapper_terrain::{
    LayeredMaterial, MapperTerrainPlugin, TerrainLod, TerrainLodMaterial, TerrainMaterial,
};
use std::path::PathBuf;

#[derive(Resource)]
struct Job {
    out: PathBuf,
    target: Handle<Image>,
    settled: u32,
}

fn main() {
    let mut args = std::env::args().skip(1);
    let glb = std::fs::canonicalize(args.next().expect("a .glb or .bsn"))
        .expect("a readable .glb or .bsn");
    let bsn = (glb.extension().is_some_and(|e| e == "bsn"))
        .then(|| std::fs::read_to_string(&glb).expect("a readable .bsn"));
    let out = PathBuf::from(args.next().expect("an output .png"));
    let first = args.next();
    let point = |text: &str| {
        let v: Vec<f32> = text.split(',').filter_map(|v| v.parse().ok()).collect();
        (v.len() == 3).then(|| Vec3::new(v[0], v[1], v[2]))
    };
    let eye = first.as_deref().and_then(point);
    let aim = args.next().as_deref().and_then(point);
    let meters: f32 = first.and_then(|v| v.parse().ok()).unwrap_or(64.);
    let heights = (glb.extension().is_some_and(|e| e == "heights")).then(|| {
        let bytes = std::fs::read(&glb).expect("a readable .heights");
        mapper_terrain::heights::Heights::read(&bytes).expect("a heights file")
    });
    let scene_file = bsn.is_some() || heights.is_some();
    // A glb inside an asset root loads from there: its shared textures are outside its folder.
    let root = glb
        .ancestors()
        .find(|p| !scene_file && p.file_name().is_some_and(|n| n == "assets"))
        .unwrap_or(glb.parent().unwrap());
    let folder = root.to_string_lossy().into_owned();
    let file = glb
        .strip_prefix(root)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    App::new()
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: folder,
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: bevy::window::ExitCondition::DontExit,
                    ..default()
                }),
        )
        .add_plugins((ScheduleRunnerPlugin::default(), MapperTerrainPlugin))
        .add_systems(
            Startup,
            move |mut commands: Commands,
                  assets: Res<AssetServer>,
                  mut images: ResMut<Assets<Image>>| {
                let target = images.add(Image::new_target_texture(
                    if timing() { 2560 } else { 800 },
                    if timing() { 1440 } else { 800 },
                    TextureFormat::Rgba8UnormSrgb,
                    None,
                ));
                let (projection, place) = match (eye, aim) {
                    (Some(eye), Some(aim)) => (
                        Projection::from(PerspectiveProjection::default()),
                        Transform::from_translation(eye).looking_at(aim, Vec3::Y),
                    ),
                    _ => (
                        Projection::from(OrthographicProjection {
                            scaling_mode: ScalingMode::FixedVertical {
                                viewport_height: meters,
                            },
                            ..OrthographicProjection::default_3d()
                        }),
                        Transform::from_xyz(0., 100., 0.).looking_at(Vec3::ZERO, Vec3::NEG_Z),
                    ),
                };
                commands.spawn((
                    Camera3d::default(),
                    RenderTarget::Image(target.clone().into()),
                    projection,
                    place,
                ));
                commands.spawn((
                    DirectionalLight::default(),
                    Transform::from_xyz(3., 8., 5.).looking_at(Vec3::ZERO, Vec3::Y),
                ));
                if let Some(h) = heights.clone() {
                    commands.spawn(TerrainLod::new(h));
                }
                if !scene_file {
                    commands.spawn(WorldAssetRoot(
                        assets.load(GltfAssetLabel::Scene(0).from_asset(file.clone())),
                    ));
                }
                commands.insert_resource(Job {
                    out: out.clone(),
                    target,
                    settled: 0,
                });
            },
        )
        .add_systems(Startup, move |world: &mut World| {
            if let Some(text) = &bsn {
                let loaded = jackdaw_bsn::load_bsn_scene(world, text).expect("the scene loads");
                println!("{} entities from the scene file", loaded.entities.len());
            }
        })
        .add_systems(Update, capture)
        .run();
}

fn timing() -> bool {
    std::env::var_os("SNAPSHOT_TIME").is_some()
}

/// What the picture waits for: a painted terrain, road or terrain drawn
/// from its heights.
type Painted = Or<(
    With<MeshMaterial3d<TerrainMaterial>>,
    With<MeshMaterial3d<LayeredMaterial>>,
    With<MeshMaterial3d<TerrainLodMaterial>>,
)>;

fn capture(
    mut commands: Commands,
    mut job: ResMut<Job>,
    drawn: Query<(), Painted>,
    levels: Query<(), With<bevy::camera::visibility::VisibilityRange>>,
    time: Res<Time>,
    mut since: Local<f32>,
    mut exit: MessageWriter<AppExit>,
) {
    if time.elapsed_secs() > 90. {
        error!("no painted terrain or road appeared");
        exit.write(AppExit::error());
    }
    // Give pipelines time to compile once the material is in place.
    if drawn.is_empty() || time.elapsed_secs() < 3. {
        return;
    }
    job.settled += 1;
    if job.settled == 200 {
        *since = time.elapsed_secs();
    }
    let last = if timing() { 1400 } else { 120 };
    if job.settled == last {
        if timing() {
            println!(
                "{:.2} ms a frame, {} meshes with a level of detail",
                (time.elapsed_secs() - *since) / (last - 200) as f32 * 1000.,
                levels.iter().count()
            );
        }
        commands
            .spawn(Screenshot::image(job.target.clone()))
            .observe(save_to_disk(job.out.clone()))
            .observe(
                |_: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| {
                    exit.write(AppExit::Success);
                },
            );
    }
}
