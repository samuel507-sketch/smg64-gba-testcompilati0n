use super::*;

#[derive(Copy, Clone)]
pub enum StageId {
    Castle,
    BobombBattlefield,
}

pub fn load(id: StageId) -> Stage<'static> {
    #[repr(align(4))]
    struct Align<T>(T);

    match id {
        StageId::Castle => {
            static DATA: Align<[u8; 48776]> = Align(*include_bytes!("../processed/castle.data"));
            bytemuck::from_bytes::<common::stages::Castle>(&DATA.0[..]).as_stage()
        }
        StageId::BobombBattlefield => {
            static DATA: Align<[u8; 53760]> =
                Align(*include_bytes!("../processed/bobomb_battlefield.data"));
            bytemuck::from_bytes::<common::stages::BobombBattlefield>(&DATA.0[..]).as_stage()
        }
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
            cam_output.to_screen.transform(Vec3::new(
                Fp::from_raw(p.x as i32),
                Fp::from_raw(p.y as i32),
                Fp::from_raw(p.z as i32),
            ))
        };

        let a = transform(tri.a);
        let b = transform(tri.b);
        let c = transform(tri.c);

        fb.render_tri(a, b, c, Color(tri.color), metrics);
    }
}
