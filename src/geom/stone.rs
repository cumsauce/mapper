//! `stone.course(d, material, rails, weather, seed)`: a course of chipped
//! stones along a line, drawn straight into the mesh builder `d`. They are
//! most of a big network's vertices (hundreds of thousands of shifted, chipped
//! corners), so this is Rust; `lib/road/kerb.luau` has the same in Luau, which
//! runs when this is absent (measured at about twice the cold time).
//!
//! `rails` is a list of `{s, foot, top, back}` (V3 points), built in f32 by
//! the caller: where the stones' face meets the ground, their top edge and
//! their back, at distance `s` along the line.
use crate::generate::api::Draw;
use crate::generate::draw::Drawing;
use mapper_terrain::surface::noise;
use mlua::{AnyUserData, Lua, Table};

type V3 = [f32; 3];

/// Stone depth into the course, and length.
const DEPTH: f32 = 0.15;
const STONE: f32 = 1.2;

#[derive(Clone, Copy)]
struct Rail {
    s: f32,
    foot: V3,
    top: V3,
    back: V3,
}

fn course(drawing: &mut Drawing, material: &str, rails: &[Rail], weather: f32, seed: u32) {
    let (Some(first), Some(last)) = (rails.first(), rails.last()) else {
        return;
    };
    // Where to cut: the rails, the joints, and often enough to show chips.
    let mut cuts: Vec<f32> = rails.iter().map(|r| r.s).collect();
    let mut stone = (first.s / STONE).ceil();
    while stone * STONE < last.s {
        let joint = stone * STONE;
        cuts.extend([joint - 0.015, joint, joint + 0.015]);
        stone += 1.;
    }
    if weather > 0. {
        let steps = ((last.s - first.s) / 0.25) as usize;
        cuts.extend((1..steps).map(|k| first.s + k as f32 * 0.25));
    }
    cuts.retain(|&s| s >= first.s && s <= last.s);
    cuts.sort_by(f32::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() < 0.004);
    let mix = |a: V3, b: V3, t: f32| -> V3 { std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t) };
    let mut rail = 0;
    let section: Vec<[V3; 4]> = cuts
        .iter()
        .map(|&s| {
            while rail + 2 < rails.len() && rails[rail + 1].s < s {
                rail += 1;
            }
            let (a, b) = (rails[rail], rails[(rail + 1).min(rails.len() - 1)]);
            let t = ((s - a.s) / (b.s - a.s).max(1e-4)).clamp(0., 1.);
            let [foot, top, back] = [
                mix(a.foot, b.foot, t),
                mix(a.top, b.top, t),
                mix(a.back, b.back, t),
            ];
            let across: V3 = std::array::from_fn(|i| (back[i] - top[i]) / DEPTH);
            let joint = ((s / STONE).round() * STONE - s).abs() < 0.006;
            let bump = noise([s, 0.5], [0.22, 1.], seed);
            let chip = 0.012
                + weather * 0.09 * (bump - 0.62).max(0.) * 2.5
                + if joint { 0.02 } else { 0. };
            let chip = chip.min((top[1] - foot[1] - 0.035).max(0.));
            let shift = weather * 0.02 * (noise([s, 7.5], [0.9, 1.], seed) - 0.5);
            let lift = weather * 0.012 * noise([(s / STONE).floor(), 3.], [1., 1.], seed);
            let at = |p: V3, over: f32, up: f32| -> V3 {
                let mut q: V3 = std::array::from_fn(|i| p[i] + across[i] * over);
                q[1] += up;
                q
            };
            [
                at(foot, shift, 0.),
                at(top, shift, lift - chip),
                at(top, shift + chip, lift),
                at(back, 0., lift),
            ]
        })
        .collect();
    let face = {
        let r = rails[0];
        [r.top[0] - r.back[0], r.top[2] - r.back[2]]
    };
    for w in section.windows(2) {
        for i in 0..3 {
            let toward = [
                [face[0], 0., face[1]],
                [face[0], DEPTH, face[1]],
                [0., 1., 0.],
            ][i];
            drawing.quad(
                material,
                [w[0][i], w[1][i], w[1][i + 1], w[0][i + 1]],
                toward,
            );
        }
    }
}

/// The `stone` natives of generators (see [`crate::api`]).
pub(crate) const LUAU: &[crate::api::Luau] = &[crate::api::luau(
    "stone.course",
    "(d: Draw, material: string, rails: {Rail}, weather: number, seed: number) -> ()",
    "A course of chipped stones along rails, drawn into `d`.",
)];

/// Shapes the `stone` natives take.
pub(crate) const SHAPES: &[crate::api::Shape] = &[crate::api::shape(
    "Rail",
    "{ s: number, foot: Vec3, top: Vec3, back: Vec3 }",
    "A cross-section of a stone course at distance `s`.",
)];

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let stone = lua.create_table()?;
    stone.set(
        "course",
        lua.create_function(
            |_, (d, material, rails, weather, seed): (AnyUserData, String, Vec<Table>, f32, u32)| {
                let rails = rails
                    .iter()
                    .map(|r| {
                        Ok(Rail {
                            s: r.get("s")?,
                            foot: r.get("foot")?,
                            top: r.get("top")?,
                            back: r.get("back")?,
                        })
                    })
                    .collect::<mlua::Result<Vec<_>>>()?;
                let mut d = d.borrow_mut::<Draw>()?;
                course(&mut d.mesh, &material, &rails, weather, seed);
                Ok(())
            },
        )?,
    )?;
    lua.globals().set("stone", stone)
}
