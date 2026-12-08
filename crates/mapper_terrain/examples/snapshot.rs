//! Loads a Mapper export the way a game would and saves a top-down picture,
//! without opening a window.
//!
//! cargo run -p mapper_terrain --example snapshot -- map.mapper.glb out.png [meters]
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
use mapper_terrain::{MapperTerrainPlugin, TerrainMaterial};
use std::path::PathBuf;

#[derive(Resource)]
struct Job {
    out: PathBuf,
    target: Handle<Image>,
    settled: u32,
}

fn main() {
    let mut args = std::env::args().skip(1);
    let glb = std::fs::canonicalize(args.next().expect("a .glb")).expect("a readable .glb");
    let out = PathBuf::from(args.next().expect("an output .png"));
    let meters: f32 = args.next().and_then(|v| v.parse().ok()).unwrap_or(64.);
    let folder = glb.parent().unwrap().to_string_lossy().into_owned();
    let file = glb.file_name().unwrap().to_string_lossy().into_owned();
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
                    800,
                    800,
                    TextureFormat::Rgba8UnormSrgb,
                    None,
                ));
                commands.spawn((
                    Camera3d::default(),
                    RenderTarget::Image(target.clone().into()),
                    Projection::from(OrthographicProjection {
                        scaling_mode: ScalingMode::FixedVertical {
                            viewport_height: meters,
                        },
                        ..OrthographicProjection::default_3d()
                    }),
                    Transform::from_xyz(0., 100., 0.).looking_at(Vec3::ZERO, Vec3::NEG_Z),
                ));
                commands.spawn((
                    DirectionalLight::default(),
                    Transform::from_xyz(3., 8., 5.).looking_at(Vec3::ZERO, Vec3::Y),
                ));
                commands.spawn(WorldAssetRoot(
                    assets.load(GltfAssetLabel::Scene(0).from_asset(file.clone())),
                ));
                commands.insert_resource(Job {
                    out: out.clone(),
                    target,
                    settled: 0,
                });
            },
        )
        .add_systems(Update, capture)
        .run();
}

fn capture(
    mut commands: Commands,
    mut job: ResMut<Job>,
    terrains: Query<(), With<MeshMaterial3d<TerrainMaterial>>>,
    time: Res<Time>,
    mut exit: MessageWriter<AppExit>,
) {
    if time.elapsed_secs() > 90. {
        error!("no painted terrain appeared");
        exit.write(AppExit::error());
    }
    // Give pipelines time to compile once the material is in place.
    if terrains.is_empty() || time.elapsed_secs() < 1. {
        return;
    }
    job.settled += 1;
    if job.settled == 120 {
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
