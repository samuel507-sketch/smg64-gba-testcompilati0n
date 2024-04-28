extern crate std;

use common::{ModelPos, ModelTri};

use std::fs;

fn main() {
    println!("cargo::rerun-if-changed=rom-data/castle.obj");
    let model = wavefront::Obj::from_file("rom-data/castle.obj").unwrap();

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

    let tris = model
        .triangles()
        .map(|tri| {
            let elem = |pos: [_; 3], i| (pos[i] * 1000.0) as i16;
            let pos = |i: usize| ModelPos {
                x: elem(tri[i].position(), 0),
                y: elem(tri[i].position(), 1),
                z: elem(tri[i].position(), 2),
            };
            ModelTri {
                a: pos(0),
                b: pos(1),
                c: pos(2),
            }
        })
        .collect::<Vec<_>>();

    fs::write("processed/castle.data", bytemuck::cast_slice(&tris)).unwrap();
}
