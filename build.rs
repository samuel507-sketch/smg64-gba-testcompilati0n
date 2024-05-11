#![feature(generic_arg_infer)]

extern crate std;

use common::{
    math::Fp,
    stages::{BobombBattlefield, Castle},
    AxisElem, ModelPoint, ModelTri, ModelVert, Texture,
};

use gba::video::Color;
use std::{collections::HashMap, fs};
use vek::*;

fn main() {
    macro_rules! process {
        ($processed:literal, $path:literal, $obj:literal, $mtl:literal, $ty:ident) => {
            println!("cargo::rerun-if-changed=rom-data/{}/{}", $path, $obj);
            let model = wavefront::Obj::from_file(format!("rom-data/{}/{}", $path, $obj)).unwrap();
            let mtl = fs::read_to_string(format!("rom-data/{}/{}", $path, $mtl)).unwrap();

            let sun_dir = Vec3::new(0.4, 0.4, -1.0).normalized();

            let mut textures = Vec::new();
            let mut texture_map = HashMap::new();

            let mut points = Vec::new();
            let mut tris = Vec::new();
            let mut axis_pos_x = Vec::new();
            let mut axis_neg_x = Vec::new();
            let mut axis_pos_y = Vec::new();
            let mut axis_neg_y = Vec::new();
            let mut axis_pos_z = Vec::new();
            let mut axis_neg_z = Vec::new();

            for pos in model.positions() {
                let p = Vec3::<f32>::from(*pos).map(|e| (e * 1000.0) as i16);
                // Swap y and z because y = up is stupid. Mirror x accordingly.
                points.push(ModelPoint {
                    pos: Vec3::new(-p.x, p.z, p.y),
                });
            }

            for (_, obj) in model.objects() {
                let mat = obj.material().unwrap_or("");

                for tri in obj.triangles() {
                    let pos = |i: usize| points[tri[i].position_index()].pos;

                    let tri_idx = tris.len() as u16;

                    let norm = Vec3::new(
                        tri[0].normal().unwrap()[0],
                        -tri[0].normal().unwrap()[2],
                        -tri[0].normal().unwrap()[1],
                    )
                    .normalized();
                    let intensity = 0.6 + norm.dot(-sun_dir) * 0.4;
                    const INTENSITY_LEVELS: u32 = 16;
                    let intensity_disc = (intensity * INTENSITY_LEVELS as f32) as u32;

                    // Fetch texture
                    let tex = texture_map.entry((mat, intensity_disc)).or_insert_with(|| {
                        let texture = mtl
                            .lines()
                            .skip_while(|l| !l.contains(mat))
                            .filter_map(|l| l.strip_prefix("map_Kd "))
                            .next()?;
                        let fname = format!("rom-data/{}/{texture}", $path);
                        let img = image::open(&fname).unwrap().into_rgb8();

                        let mut make_mipmap = |mip: isize| {
                            let mut texels = [0; 32 * 32];
                            for j in 0..32 {
                                for i in 0..32 {
                                    let px_at = |x, y| {
                                        img.get_pixel(
                                            ((x as f32 / 32.0).rem_euclid(1.0) * img.width() as f32)
                                                as u32,
                                            ((y as f32 / 32.0).rem_euclid(1.0)
                                                * img.height() as f32)
                                                as u32,
                                        )
                                        .0
                                    };

                                    let mut col = Vec3::<f32>::zero();
                                    for l in -mip..mip + 1 {
                                        for k in -mip..mip + 1 {
                                            col += Vec3::<u8>::from(px_at(
                                                i as isize + k,
                                                j as isize + l,
                                            ))
                                            .as_()
                                                / (mip * 2 + 1).pow(2) as f32;
                                        }
                                    }
                                    let col_conv = col.map(|e| {
                                        (e as u32 * intensity_disc / 8 / INTENSITY_LEVELS) as u16
                                    });
                                    let color = Color::new()
                                        .with_red(col_conv.x)
                                        .with_green(col_conv.y)
                                        .with_blue(col_conv.z);
                                    let transparent = px_at(i as isize, j as isize) == [255; 3];
                                    // Texture gets flipped vertically
                                    texels[(31 - j) * 32 + i] = if transparent {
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
                            (n + 1, total + Vec3::<u8>::from(px.0).as_() / 255.0)
                        });
                        let avg_color = total / n as f32;

                        Some((texture_m0_id, texture_m1_id, avg_color))
                    });

                    let obj_color = if let Some((_, _, avg_color)) = tex {
                        *avg_color
                    } else {
                        Vec3::zero()
                    };

                    let vert = |i: usize| ModelVert {
                        point: tri[i].position_index() as u16,
                        uv: Vec2::new(
                            (tri[i].uv().unwrap_or_default()[0] * 256.0) as i16,
                            (tri[i].uv().unwrap_or_default()[1] * 256.0) as i16,
                        ),
                    };

                    tris.push(ModelTri {
                        a: vert(0),
                        b: vert(1),
                        c: vert(2),
                        color: (obj_color * intensity)
                            .map2(Vec3::iota(), |e, i: u16| ((e * 31.0) as u16) << (i * 5))
                            .reduce_bitor(),
                        norm: norm.map(Fp::from_f32),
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
                        tex_m0: tex.unwrap().0 as u16,
                        tex_m1: tex.unwrap().1 as u16,
                    });

                    axis_pos_x.push(AxisElem {
                        tri_idx,
                        axis_test: pos(0).x.max(pos(1).x).max(pos(2).x),
                    });
                    axis_neg_x.push(AxisElem {
                        tri_idx,
                        axis_test: -pos(0).x.min(pos(1).x).min(pos(2).x),
                    });
                    axis_pos_y.push(AxisElem {
                        tri_idx,
                        axis_test: pos(0).y.max(pos(1).y).max(pos(2).y),
                    });
                    axis_neg_y.push(AxisElem {
                        tri_idx,
                        axis_test: -pos(0).y.min(pos(1).y).min(pos(2).y),
                    });
                    axis_pos_z.push(AxisElem {
                        tri_idx,
                        axis_test: pos(0).z.max(pos(1).z).max(pos(2).z),
                    });
                    axis_neg_z.push(AxisElem {
                        tri_idx,
                        axis_test: -pos(0).z.min(pos(1).z).min(pos(2).z),
                    });
                }
            }

            let order = |e: &AxisElem, axis: Vec3<f32>| {
                let t = &tris[e.tri_idx as usize];
                let a = points[t.a.point as usize].pos.as_::<f32>();
                let b = points[t.b.point as usize].pos.as_::<f32>();
                let c = points[t.c.point as usize].pos.as_::<f32>();
                (((a + b + c) * -axis).sum() + (a.z + b.z + c.z) * 1.0) as i32
            };

            axis_pos_x.sort_by_key(|e| order(e, Vec3::unit_x()));
            axis_neg_x.sort_by_key(|e| order(e, -Vec3::unit_x()));
            axis_pos_y.sort_by_key(|e| order(e, Vec3::unit_y()));
            axis_neg_y.sort_by_key(|e| order(e, -Vec3::unit_y()));
            axis_pos_z.sort_by_key(|e| order(e, Vec3::unit_z()));
            axis_neg_z.sort_by_key(|e| order(e, -Vec3::unit_z()));

            let model = $ty {
                points: *<&[_; _]>::try_from(&points[..])
                    .unwrap_or_else(|_| panic!("{} is the wrong length", points.len())),
                tris: *<&[_; _]>::try_from(&tris[..])
                    .unwrap_or_else(|_| panic!("{} is the wrong length", tris.len())),
                axis_pos_x: *<&[_; _]>::try_from(&axis_pos_x[..])
                    .unwrap_or_else(|_| panic!("{} is the wrong length", axis_pos_x.len())),
                axis_neg_x: *<&[_; _]>::try_from(&axis_neg_x[..])
                    .unwrap_or_else(|_| panic!("{} is the wrong length", axis_neg_x.len())),
                axis_pos_y: *<&[_; _]>::try_from(&axis_pos_y[..])
                    .unwrap_or_else(|_| panic!("{} is the wrong length", axis_pos_y.len())),
                axis_neg_y: *<&[_; _]>::try_from(&axis_neg_y[..])
                    .unwrap_or_else(|_| panic!("{} is the wrong length", axis_neg_y.len())),
                axis_pos_z: *<&[_; _]>::try_from(&axis_pos_z[..])
                    .unwrap_or_else(|_| panic!("{} is the wrong length", axis_pos_z.len())),
                axis_neg_z: *<&[_; _]>::try_from(&axis_neg_z[..])
                    .unwrap_or_else(|_| panic!("{} is the wrong length", axis_neg_z.len())),
                textures: *<&[_; _]>::try_from(&textures[..])
                    .unwrap_or_else(|_| panic!("{} is the wrong length", textures.len())),
            };

            fs::write(
                format!("processed/{}", $processed),
                bytemuck::bytes_of(&model),
            )
            .unwrap();
        };
    }

    process!("castle.data", "castle", "castle.obj", "castle.mtl", Castle);
    process!(
        "bobomb_battlefield.data",
        "Bob-omb Battlefield",
        "Bob-omb Battlefield.obj",
        "Bob-omb Battlefield.mtl",
        BobombBattlefield
    );
}
