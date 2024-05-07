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
            static DATA: Align<[u8; 59228]> = Align(*include_bytes!("../processed/castle.data"));
            bytemuck::from_bytes::<common::stages::Castle>(&DATA.0[..]).as_stage()
        }
        StageId::BobombBattlefield => {
            static DATA: Align<[u8; 65416]> =
                Align(*include_bytes!("../processed/bobomb_battlefield.data"));
            bytemuck::from_bytes::<common::stages::BobombBattlefield>(&DATA.0[..]).as_stage()
        }
    }
}

#[link_section = ".iwram"]
#[inline(never)]
pub fn render(stage: &Stage, cam_output: &CameraOutput, fb: Fb, metrics: &mut Metrics) {
    let axes = [
        (stage.axis_neg_x, -Vec3::unit_x(), -cam_output.camera.pos.x),
        (stage.axis_pos_x, Vec3::unit_x(), cam_output.camera.pos.x),
        (stage.axis_neg_y, -Vec3::unit_y(), -cam_output.camera.pos.y),
        (stage.axis_pos_y, Vec3::unit_y(), cam_output.camera.pos.y),
        (stage.axis_neg_z, -Vec3::unit_z(), -cam_output.camera.pos.z),
        (stage.axis_pos_z, Vec3::unit_z(), cam_output.camera.pos.z),
    ];
    let (axis, _, axis_test) = axes
        .iter()
        .max_by_key(|(_, dir, _)| cam_output.dir.dot(*dir))
        .unwrap();

    black_box(axis);

    for e in axis.iter().rev() {
        // TODO: Get this working properly to quickly cull triangles behind camera
        if Fp::from_raw(e.axis_test as i32) < *axis_test {
            continue;
        }

        let tri = unsafe { &stage.tris.get_unchecked(e.tri_idx as usize) };

        let to_vek = |p: &ModelPos| {
            Vec3::new(
                Fp::from_raw(p.x as i32),
                Fp::from_raw(p.y as i32),
                Fp::from_raw(p.z as i32),
            )
        };

        let a = to_vek(&tri.a);
        let b = to_vek(&tri.b);
        let c = to_vek(&tri.c);

        let a = cam_output.to_screen.transform(a);
        let b = cam_output.to_screen.transform(b);
        let c = cam_output.to_screen.transform(c);

        // black_box((&tri.a, &tri.b, &tri.c));

        fb.render_tri(a, b, c, Color(tri.color), metrics);
    }
}
