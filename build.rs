extern crate std;

use common::{ModelPos, ModelTri};

use std::{
    collections::HashMap,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
};
use vek::*;

fn main() {
    println!("cargo::rerun-if-changed=rom-data/castle.obj");
    let model = wavefront::Obj::from_file("rom-data/castle.obj").unwrap();
    let mtl = fs::read_to_string("rom-data/castle.mtl").unwrap();

    let (min, max) = model
        .triangles()
        .flatten()
        .map(|vert| vert.position())
        .fold(([f32::MAX; 3], [f32::MIN; 3]), |(mut min, mut max), p| {
            for i in 0..3 {
                min[i] = min[i].min(p[i]);
                max[i] = max[i].max(p[i]);
            }
            (min, max)
        });

    println!("cargo:warning = min = {min:?}, max = {max:?}");

    let mut tris = Vec::new();

    let mut textures = HashMap::<&str, _>::default();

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
            let fname = format!("rom-data/castle/{texture}");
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
            // Swap y and z because y = up is stupid
            let pos = |i: usize| ModelPos {
                x: elem(tri[i].position(), 0),
                y: elem(tri[i].position(), 2),
                z: elem(tri[i].position(), 1),
            };

            let intensity = 0.5 - Vec3::<f32>::from(tri[0].normal().unwrap()).normalized().y * 0.5;
            tris.push(ModelTri {
                a: pos(0),
                b: pos(1),
                c: pos(2),
                color: (obj_color * intensity)
                    .map2(Vec3::iota(), |e, i: u16| ((e * 31.0) as u16) << (i * 5))
                    .reduce_bitor(),
            });
        }
    }

    tris.sort_by_key(|t| t.a.z.max(t.b.z).max(t.c.z));

    fs::write("processed/castle.data", bytemuck::cast_slice(&tris)).unwrap();
}
