extern crate std;

use std::{fs, io::Write};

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

    let mut data = Vec::new();
    for tri in model.triangles() {
        for vert in tri {
            for e in vert.position() {
                data.extend(((e * 1000.0) as i16).to_le_bytes());
            }
        }
    }

    fs::write("processed/castle.data", data).unwrap();
}
