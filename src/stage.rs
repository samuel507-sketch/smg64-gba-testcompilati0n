use super::*;
use common::Stage;

pub enum StageId {
    Castle,
}

pub fn load(id: StageId) -> Stage<'static> {
    static CASTLE: [u8; 27872] = *include_bytes!("../processed/castle.data");

    match id {
        StageId::Castle => bytemuck::from_bytes::<common::Castle>(&CASTLE[..]).as_stage(),
    }
}

#[link_section = ".iwram"]
pub fn render(stage: &Stage, cam_output: &CameraOutput, fb: Fb, metrics: &mut Metrics) {
    let axes = [
        (stage.axis_neg_x, -Vec3::unit_x()),
        (stage.axis_pos_x, Vec3::unit_x()),
        (stage.axis_neg_y, -Vec3::unit_y()),
        (stage.axis_pos_y, Vec3::unit_y()),
        (stage.axis_neg_z, -Vec3::unit_z()),
        (stage.axis_pos_z, Vec3::unit_z()),
    ];
    let axis = axes
        .iter()
        .max_by_key(|(_, dir)| cam_output.dir.dot(*dir))
        .unwrap()
        .0;

    for e in axis {
        let tri = stage.tris[e.tri_idx as usize];

        let transform = |p: ModelPos| {
            let p = Vec3::new(
                Fp::from_raw(p.x as i32),
                Fp::from_raw(p.y as i32),
                Fp::from_raw(p.z as i32),
            );
            p.apply(&cam_output.to_screen)
        };

        let a = transform(tri.a);
        let b = transform(tri.b);
        let c = transform(tri.c);

        fb.render_tri(a, b, c, Color(tri.color), metrics);
    }
}
