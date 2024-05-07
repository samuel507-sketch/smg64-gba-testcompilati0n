#![feature(generic_arg_infer)]

extern crate std;

use common::{
    math::Fp,
    stages::{BobombBattlefield, Castle},
    AxisElem, ModelTri, ModelVert,
};

use std::{
    collections::HashMap,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
};
use vek::*;

fn main() {
    macro_rules! process {
        ($processed:literal, $path:literal, $obj:literal, $mtl:literal, $ty:ident) => {
            println!("cargo::rerun-if-changed=rom-data/{}/{}", $path, $obj);
            let model = wavefront::Obj::from_file(format!("rom-data/{}/{}", $path, $obj)).unwrap();
            let mtl = fs::read_to_string(format!("rom-data/{}/{}", $path, $mtl)).unwrap();

            let sun_dir = Vec3::new(0.4, 0.4, -1.0).normalized();

            let mut textures = HashMap::<&str, _>::default();

            let mut tris = Vec::new();
            let mut axis_pos_x = Vec::new();
            let mut axis_neg_x = Vec::new();
            let mut axis_pos_y = Vec::new();
            let mut axis_neg_y = Vec::new();
            let mut axis_pos_z = Vec::new();
            let mut axis_neg_z = Vec::new();

            for (_, obj) in model.objects() {
                let mat = obj.material().unwrap_or("");

                let mut hasher = DefaultHasher::default();
                mat.hash(&mut hasher);
                let obj_hash = hasher.finish();

                let tex = textures.entry(mat).or_insert_with(|| {
                    println!("{mat}");
                    let texture = mtl
                        .lines()
                        .skip_while(|l| !l.contains(mat))
                        .filter_map(|l| l.strip_prefix("map_Kd "))
                        .next()?;
                    let fname = format!("rom-data/{}/{texture}", $path);
                    println!("fname = {fname}");
                    Some(image::open(&fname).unwrap().into_rgb8())
                });

                let obj_color = if let Some(tex) = tex {
                    let (n, total) = tex.pixels().fold((0, Vec3::zero()), |(n, total), px| {
                        (n + 1, total + Vec3::<u8>::from(px.0).as_() / 255.0)
                    });
                    total / n as f32
                } else {
                    panic!("");
                    Vec3::iota().map(|i: u64| ((obj_hash >> (i * 5)) % 32) as f32 / 32.0)
                };

                for tri in obj.triangles() {
                    let elem = |pos: [_; 3], i| (pos[i] * 1000.0) as i16;
                    // Swap y and z because y = up is stupid. Mirror x accordingly.
                    let pos = |i: usize| {
                        Vec3::new(
                            -elem(tri[i].position(), 0),
                            elem(tri[i].position(), 2),
                            elem(tri[i].position(), 1),
                        )
                    };

                    let tri_idx = tris.len() as u16;

                    let norm = Vec3::new(
                        tri[0].normal().unwrap()[0],
                        -tri[0].normal().unwrap()[2],
                        -tri[0].normal().unwrap()[1],
                    )
                    .normalized();
                    let intensity = 0.6 + norm.dot(-sun_dir) * 0.4;

                    let vert = |i: usize| ModelVert {
                        pos: pos(i),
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
                let a = t.a.pos.as_::<f32>();
                let b = t.b.pos.as_::<f32>();
                let c = t.c.pos.as_::<f32>();
                (((a + b + c) * -axis).sum() + (a.z + b.z + c.z) * 1.0) as i32
            };

            axis_pos_x.sort_by_key(|e| order(e, Vec3::unit_x()));
            axis_neg_x.sort_by_key(|e| order(e, -Vec3::unit_x()));
            axis_pos_y.sort_by_key(|e| order(e, Vec3::unit_y()));
            axis_neg_y.sort_by_key(|e| order(e, -Vec3::unit_y()));
            axis_pos_z.sort_by_key(|e| order(e, Vec3::unit_z()));
            axis_neg_z.sort_by_key(|e| order(e, -Vec3::unit_z()));

            let model = $ty {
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
