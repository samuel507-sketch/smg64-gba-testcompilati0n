#![feature(generic_arg_infer)]

extern crate std;

use common::{
    figures::Mario,
    math::Fp,
    stages::{BobombBattlefield, Castle, CastleInterior},
    AxisElem, ModelPoint, ModelTri, ModelVert, OrderedAxes, Stage, Texture,
};

use gba::video::Color;
use std::{collections::HashMap, fs};
use vek::*;

struct ModelData {
    points: Vec<ModelPoint>,
    tris: Vec<ModelTri>,
    textures: Vec<Texture>,
    axes: OrderedAxes<Vec<AxisElem>>,
}

impl ModelData {
    pub fn generate(
        asset_dir: &str,
        obj_fname: &str,
        mtl_fname: &str,
        shading: f32,
        sun_dir: Vec3<f32>,
    ) -> Self {
        println!("cargo::rerun-if-changed={}/{}", asset_dir, obj_fname);
        println!("cargo::rerun-if-changed={}/{}", asset_dir, mtl_fname);

        let obj_fname = format!("{}/{}", asset_dir, obj_fname);
        println!("Attempting to open {obj_fname:?}...");
        let model = wavefront::Obj::from_file(obj_fname).unwrap();
        let mtl_fname = format!("{}/{}", asset_dir, mtl_fname);
        println!("Attempting to open {mtl_fname:?}...");
        let mtl = fs::read_to_string(mtl_fname).unwrap();

        let mut textures = Vec::new();
        let mut texture_map = HashMap::new();

        let mut points = Vec::new();
        let mut tris = Vec::new();

        for pos in model.positions() {
            let p = Vec3::<f32>::from(*pos).map(|e| (e * 1000.0) as i16);
            // Swap y and z because y = up is stupid. Mirror x accordingly.
            points.push(ModelPoint {
                pos: Vec3::new(-p.x, p.z, p.y),
            });
        }

        for (_, obj) in model.objects() {
            for tri in obj.triangles() {
                let pos = |i: usize| points[tri.vertices()[i].position_index()].pos;

                let tri_idx = tris.len() as u16;

                let a = points[tri.vertices()[0].position_index()]
                    .pos
                    .map(|e| e as f32);
                let b = points[tri.vertices()[1].position_index()]
                    .pos
                    .map(|e| e as f32);
                let c = points[tri.vertices()[2].position_index()]
                    .pos
                    .map(|e| e as f32);

                let norm = (a - b).cross(c - b).normalized();
                let intensity = Lerp::lerp(1.0, 0.5 + norm.dot(-sun_dir) * 0.5, shading);
                const INTENSITY_LEVELS: u32 = 6;
                let intensity_disc =
                    (intensity * INTENSITY_LEVELS as f32 / shading.max(0.01)) as u32;

                let mat = tri.material().map_or("", |m| m.name());

                // Fetch texture
                let tex = texture_map.entry((mat, intensity_disc)).or_insert_with(|| {
                    let texture = mtl
                        .lines()
                        .skip_while(|l| !l.contains(mat))
                        .filter_map(|l| l.strip_prefix("map_Kd ").or(l.strip_prefix("map_d ")))
                        .next()?;
                    let fname = format!("{}/{texture}", asset_dir);
                    println!("Attempting to open {fname:?}...");
                    let img = image::open(&fname).unwrap().into_rgba8();

                    let mut tex_transparent = false;

                    let mut make_mipmap = |mip: isize| {
                        let mut texels = [0; 32 * 32];
                        for j in 0..32 {
                            for i in 0..32 {
                                let px_at = |x, y| {
                                    img.get_pixel(
                                        ((x as f32 / 32.0).rem_euclid(1.0) * img.width() as f32)
                                            as u32,
                                        ((y as f32 / 32.0).rem_euclid(1.0) * img.height() as f32)
                                            as u32,
                                    )
                                    .0
                                };

                                let mut col = Vec3::<f32>::zero();
                                for l in -mip..mip + 1 {
                                    for k in -mip..mip + 1 {
                                        col +=
                                            Vec4::<u8>::from(px_at(i as isize + k, j as isize + l))
                                                .xyz()
                                                .as_()
                                                / (mip * 2 + 1).pow(2) as f32;
                                    }
                                }
                                let col_conv = col.map(|e| {
                                    ((e / 256.0 * intensity) * 32.0).clamp(0.0, 31.0) as u16
                                });
                                let color = Color::new()
                                    .with_red(col_conv.x)
                                    .with_green(col_conv.y)
                                    .with_blue(col_conv.z);
                                let transparent = px_at(i as isize, j as isize)[3] < 128;
                                // Texture gets flipped vertically
                                texels[(31 - j) * 32 + i] = if transparent {
                                    tex_transparent = true;
                                    0 // Any bit pattern without the top bit set is transparent
                                } else {
                                    color.0 | 0x8000
                                };
                            }
                        }

                        let texture_id = textures.len();
                        textures.push(Texture { texels });
                        texture_id
                    };

                    let texture_m0_id = make_mipmap(0);
                    let texture_m1_id = make_mipmap(1);

                    let (n, total) = img.pixels().fold((0, Vec3::zero()), |(n, total), px| {
                        (n + 1, total + Vec4::<u8>::from(px.0).xyz().as_() / 255.0)
                    });
                    let avg_color = total / n as f32;

                    Some((texture_m0_id, texture_m1_id, avg_color, tex_transparent))
                });

                let obj_color = if let Some((_, _, avg_color, _)) = tex {
                    *avg_color
                } else {
                    Vec3::one()
                };

                let vert = |i: usize| ModelVert {
                    point: tri.vertices()[i].position_index() as u16,
                    uv: Vec2::new(
                        (tri.vertices()[i].uv().unwrap_or_default()[0] * 256.0) as i16,
                        (tri.vertices()[i].uv().unwrap_or_default()[1] * 256.0) as i16,
                    ),
                };

                let color_bits = (obj_color * intensity)
                    .map2(Vec3::iota(), |e, i: u16| ((e * 31.0) as u16) << (i * 5))
                    .reduce_bitor();

                tris.push(ModelTri {
                    a: vert(0),
                    b: vert(1),
                    c: vert(2),
                    color: if tex.map_or(false, |e| e.3) {
                        color_bits | 0x8000
                    } else {
                        color_bits
                    },
                    norm: norm.map(|e| (e * 256.0) as i16),
                    min: Vec3::new(
                        pos(0).x.min(pos(1).x).min(pos(2).x),
                        pos(0).y.min(pos(1).y).min(pos(2).y),
                        pos(0).z.min(pos(1).z).min(pos(2).z),
                    ),
                    max: Vec3::new(
                        pos(0).x.max(pos(1).x).max(pos(2).x),
                        pos(0).y.max(pos(1).y).max(pos(2).y),
                        pos(0).z.max(pos(1).z).max(pos(2).z),
                    ),
                    tex_m0: tex.map_or(0, |e| e.0) as u16,
                    tex_m1: tex.map_or(0, |e| e.1) as u16,
                });
            }
        }

        let mut axis_pos_x = Vec::new();
        let mut axis_neg_x = Vec::new();
        let mut axis_pos_y = Vec::new();
        let mut axis_neg_y = Vec::new();
        let mut axis_pos_z = Vec::new();
        let mut axis_neg_z = Vec::new();

        for (tri_idx, tri) in tris.iter().enumerate() {
            let tri_idx = tri_idx as u16;
            let pos = |v: &ModelVert| points[v.point as usize].pos;

            axis_pos_x.push(AxisElem {
                tri_idx,
                axis_test: pos(&tri.a).x.max(pos(&tri.b).x).max(pos(&tri.c).x),
            });
            axis_neg_x.push(AxisElem {
                tri_idx,
                axis_test: -pos(&tri.a).x.min(pos(&tri.b).x).min(pos(&tri.c).x),
            });
            axis_pos_y.push(AxisElem {
                tri_idx,
                axis_test: pos(&tri.a).y.max(pos(&tri.b).y).max(pos(&tri.c).y),
            });
            axis_neg_y.push(AxisElem {
                tri_idx,
                axis_test: -pos(&tri.a).y.min(pos(&tri.b).y).min(pos(&tri.c).y),
            });
            axis_pos_z.push(AxisElem {
                tri_idx,
                axis_test: pos(&tri.a).z.max(pos(&tri.b).z).max(pos(&tri.c).z),
            });
            axis_neg_z.push(AxisElem {
                tri_idx,
                axis_test: -pos(&tri.a).z.min(pos(&tri.b).z).min(pos(&tri.c).z),
            });
        }

        let order = |e: &AxisElem, axis: Vec3<f32>| {
            let t = &tris[e.tri_idx as usize];
            let a = points[t.a.point as usize].pos.as_::<f32>();
            let b = points[t.b.point as usize].pos.as_::<f32>();
            let c = points[t.c.point as usize].pos.as_::<f32>();
            (a.dot(axis) + b.dot(axis) + c.dot(axis)) as i32
        };

        let is_infront = |a: &ModelTri, b: &ModelTri, axis: Vec3<f32>| {
            let base = points[b.a.point as usize].pos.as_::<f32>();
            let norm = b.norm.map(|e| e as f32 / 256.0);

            [a.a, a.b, a.c].iter().all(|v| {
                let p = points[v.point as usize].pos.as_::<f32>();

                (p - base).dot(norm) /* * norm.dot(axis)*/ > 0.0
            })
        };

        use core::cmp::Ordering;

        let cmp = |a: &AxisElem, b: &AxisElem, axis: Vec3<f32>| {
            let a_tri = &tris[a.tri_idx as usize];
            let b_tri = &tris[b.tri_idx as usize];

            if is_infront(a_tri, b_tri, axis) {
                Ordering::Less
            } else if is_infront(b_tri, a_tri, axis) {
                Ordering::Greater
            } else {
                order(a, axis).cmp(&order(b, axis))
            }
        };

        axis_pos_x.sort_by_key(|e| order(e, -Vec3::unit_x()));
        axis_neg_x.sort_by_key(|e| order(e, Vec3::unit_x()));
        axis_pos_y.sort_by_key(|e| order(e, -Vec3::unit_y()));
        axis_neg_y.sort_by_key(|e| order(e, Vec3::unit_y()));
        axis_pos_z.sort_by_key(|e| order(e, -Vec3::unit_z()));
        axis_neg_z.sort_by_key(|e| order(e, Vec3::unit_z()));

        // axis_pos_x.sort_by(|a, b| cmp(a, b, Vec3::unit_x()));
        // axis_neg_x.sort_by(|a, b| cmp(a, b, -Vec3::unit_x()));
        // axis_pos_y.sort_by(|a, b| cmp(a, b, Vec3::unit_y()));
        // axis_neg_y.sort_by(|a, b| cmp(a, b, -Vec3::unit_y()));
        // axis_pos_z.sort_by(|a, b| cmp(a, b, Vec3::unit_z()));
        // axis_neg_z.sort_by(|a, b| cmp(a, b, -Vec3::unit_z()));

        ModelData {
            points,
            tris,
            textures,
            axes: OrderedAxes {
                pos_x: axis_pos_x,
                neg_x: axis_neg_x,
                pos_y: axis_pos_y,
                neg_y: axis_neg_y,
                pos_z: axis_pos_z,
                neg_z: axis_neg_z,
            },
        }
    }

    fn axes_to_arrays<const N: usize>(&self) -> OrderedAxes<[AxisElem; N]> {
        OrderedAxes {
            pos_x: *<&[_; N]>::try_from(&self.axes.pos_x[..])
                .unwrap_or_else(|_| panic!("{} is the wrong length", self.axes.pos_x.len())),
            neg_x: *<&[_; N]>::try_from(&self.axes.neg_x[..])
                .unwrap_or_else(|_| panic!("{} is the wrong length", self.axes.neg_x.len())),
            pos_y: *<&[_; N]>::try_from(&self.axes.pos_y[..])
                .unwrap_or_else(|_| panic!("{} is the wrong length", self.axes.pos_y.len())),
            neg_y: *<&[_; N]>::try_from(&self.axes.neg_y[..])
                .unwrap_or_else(|_| panic!("{} is the wrong length", self.axes.neg_y.len())),
            pos_z: *<&[_; N]>::try_from(&self.axes.pos_z[..])
                .unwrap_or_else(|_| panic!("{} is the wrong length", self.axes.pos_z.len())),
            neg_z: *<&[_; N]>::try_from(&self.axes.neg_z[..])
                .unwrap_or_else(|_| panic!("{} is the wrong length", self.axes.neg_z.len())),
        }
    }

    fn generate_grid(&self) -> (Vec<u16>, [[(u16, u16); 64]; 64]) {
        let mut tri_ids = Vec::new();
        let mut grid = [[(0, 0); 64]; 64];

        for j in 0..64 {
            for i in 0..64 {
                let border = 0.75;

                let grid_pos = |e: usize| e as f32;
                let grid_cell = Aabr {
                    min: (Vec2::new(i, j).map(grid_pos) - 32.0) * Stage::GRID_SCALE as f32 - border,
                    max: (Vec2::new(i + 1, j + 1).map(grid_pos) - 32.0) * Stage::GRID_SCALE as f32
                        + border,
                };

                let tri_start = tri_ids.len();
                for (tri_idx, tri) in self.tris.iter().enumerate() {
                    let vert_pos = |v: ModelVert| self.points[v.point as usize].pos_fixed().xy();
                    let in_cell = grid_cell.collides_with_aabr(Aabr {
                        min: Vec2::<Fp>::min(
                            Vec2::min(vert_pos(tri.a), vert_pos(tri.b)),
                            vert_pos(tri.c),
                        )
                        .map(|e| e.to_f32()),
                        max: Vec2::<Fp>::max(
                            Vec2::max(vert_pos(tri.a), vert_pos(tri.b)),
                            vert_pos(tri.c),
                        )
                        .map(|e| e.to_f32()),
                    });
                    if in_cell {
                        tri_ids.push(tri_idx as u16);
                    }
                }
                let tri_end = tri_ids.len();
                grid[j][i] = (tri_start as u16, tri_end as u16);
            }
        }

        (tri_ids, grid)
    }
}

fn main() {
    let sun_dir = Vec3::new(0.2, -0.4, -1.0).normalized();

    macro_rules! process_stage {
        ($processed:literal, $asset_dir:literal, $obj_fname:literal, $mtl_fname:literal, $ty:ident $(,)?) => {
            let model = ModelData::generate($asset_dir, $obj_fname, $mtl_fname, 0.75, sun_dir);

            let (grid_tris, grid) = model.generate_grid();

            let model = $ty {
                points: *<&[_; _]>::try_from(&model.points[..]).unwrap_or_else(|err| {
                    panic!(
                        "{} is the wrong length for {}.points: {err}",
                        model.points.len(),
                        stringify!($ty)
                    )
                }),
                tris: *<&[_; _]>::try_from(&model.tris[..]).unwrap_or_else(|err| {
                    panic!(
                        "{} is the wrong length for {}.tris: {err}",
                        model.tris.len(),
                        stringify!($ty)
                    )
                }),
                axes: model.axes_to_arrays(),
                textures: *<&[_; _]>::try_from(&model.textures[..]).unwrap_or_else(|err| {
                    panic!(
                        "{} is the wrong length for {}.textures: {err}",
                        model.textures.len(),
                        stringify!($ty)
                    )
                }),
                grid_tris: *<&[_; _]>::try_from(&grid_tris[..]).unwrap_or_else(|err| {
                    panic!(
                        "{} is the wrong length for {}.grid_tris: {err}",
                        grid_tris.len(),
                        stringify!($ty)
                    )
                }),
                grid,
            };

            fs::write(
                format!("processed/{}", $processed),
                bytemuck::bytes_of(&model),
            )
            .unwrap();
        };
    }

    macro_rules! process_figure {
        ($processed:literal, $asset_dir:literal, $obj_fname:literal, $mtl_fname:literal, $ty:ident, [$([$($anim_model:literal),* $(,)?]),* $(,)?] $(,)?) => {
            let mut model = ModelData::generate($asset_dir, $obj_fname, $mtl_fname, 0.5, -Vec3::unit_z());

            let mut keyframes = Vec::new();
            let mut anims = Vec::new();
            $({
                let anim_start = keyframes.len() as u32;
                $({
                    let mut anim = ModelData::generate($asset_dir, $anim_model, $mtl_fname, 0.5, -Vec3::unit_z());
                    let keyframe_start = model.points.len() as u32;
                    model.points.append(&mut anim.points);
                    let keyframe_end = model.points.len() as u32;
                    keyframes.push((keyframe_start, keyframe_end));
                })*
                let anim_end = keyframes.len() as u32;
                anims.push((anim_start, anim_end));
            })*

            let model = $ty {
                points: *<&[_; _]>::try_from(&model.points[..])
                    .unwrap_or_else(|err| panic!("{} is the wrong length for {}.points: {err}", model.points.len(), stringify!($ty))),
                keyframes: *<&[_; _]>::try_from(&keyframes[..])
                    .unwrap_or_else(|err| panic!("{} is the wrong length for {}.keyframes: {err}", keyframes.len(), stringify!($ty))),
                anims: *<&[_; _]>::try_from(&anims[..])
                    .unwrap_or_else(|err| panic!("{} is the wrong length for {}.anims: {err}", anims.len(), stringify!($ty))),
                tris: *<&[_; _]>::try_from(&model.tris[..])
                    .unwrap_or_else(|err| panic!("{} is the wrong length for {}.tris: {err}", model.tris.len(), stringify!($ty))),
                axes: model.axes_to_arrays(),
                textures: *<&[_; _]>::try_from(&model.textures[..])
                    .unwrap_or_else(|err| panic!("{} is the wrong length for {}.textures: {err}", model.textures.len(), stringify!($ty))),
            };

            fs::write(
                format!("processed/{}", $processed),
                bytemuck::bytes_of(&model),
            )
            .unwrap();
        };
    }

    // process_stage!(
    //     "castle.data",
    //     "rom-data/castle",
    //     "castle.obj",
    //     "castle.mtl",
    //     Castle,
    // );
    // process_stage!(
    //     "castle.data",
    //     "rom-data/Peachs_Castle_Exterior-simplify",
    //     "Peachs Castle Exterior-simplify.obj",
    //     "Peachs Castle Exterior-simplify.mtl",
    //     Castle
    // );
    // process_stage!(
    //     "castle.data",
    //     "rom-data/Peach's Castle",
    //     "Peach's Castle.obj",
    //     "Peach's Castle.mtl",
    //     Castle
    // );
    process_stage!(
        "castle_exterior.data",
        "rom-data/castle_exterior",
        "castle_exterior.obj",
        "castle_exterior.mtl",
        Castle
    );
    // process_stage!(
    //     "castle-interior.data",
    //     "rom-data/Peachs Castle 1F",
    //     "Peachs Castle 1F.obj",
    //     "Peachs Castle 1F.mtl",
    //     CastleInterior,
    // );
    process_stage!(
        "castle_interior.data",
        "rom-data/castle_interior",
        "castle_interior.obj",
        "castle_interior.mtl",
        CastleInterior,
    );
    // process_stage!(
    //     "bobomb_battlefield.data",
    //     "rom-data/Bob-omb Battlefield",
    //     "Bob-omb Battlefield.obj",
    //     "Bob-omb Battlefield.mtl",
    //     BobombBattlefield,
    // );
    process_stage!(
        "bob.data",
        "rom-data/bob",
        "bob.obj",
        "bob.mtl",
        BobombBattlefield,
    );

    process_figure!(
        "mario.data",
        "data/mario2",
        "mario.obj",
        "mario.mtl",
        Mario,
        [
            ["mario-stand-0.obj"],
            ["mario-run-0.obj", "mario-run-1.obj", "mario-run-2.obj"],
            ["mario-jump-0.obj"],
            ["mario-crouch-0.obj"],
            ["mario-longjump-0.obj"],
            ["mario-dive-0.obj"],
        ],
    );
}
