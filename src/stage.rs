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
            static DATA: Align<[u8; 826828]> = Align(*include_bytes!("../processed/castle.data"));
            bytemuck::from_bytes::<common::stages::Castle>(&DATA.0[..]).as_stage()
        }
        StageId::BobombBattlefield => {
            static DATA: Align<[u8; 514984]> =
                Align(*include_bytes!("../processed/bobomb_battlefield.data"));
            bytemuck::from_bytes::<common::stages::BobombBattlefield>(&DATA.0[..]).as_stage()
        }
    }
}

#[link_section = ".iwram"]
#[inline(never)]
pub fn render(stage: &Stage<'static>, cam_output: &CameraOutput, fb: Fb, metrics: &Metrics) {
    use draw::Tri;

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
        if Fp::from_i32(e.axis_test as i32) / Fp::from_i32(256) < *axis_test {
            continue;
        }

        let tri = unsafe { &stage.tris.get_unchecked(e.tri_idx as usize) };

        let (a, b, c) = (tri.a.pos_fixed(), tri.b.pos_fixed(), tri.c.pos_fixed());

        // Cull the triangle if we're behind it
        if (a - cam_output.camera.pos).dot(tri.norm) > Fp::zero() {
            continue;
        }

        let transform_start = metrics.transform_timer.start();
        let a = cam_output.to_screen.transform(a);
        let b = cam_output.to_screen.transform(b);
        let c = cam_output.to_screen.transform(c);
        metrics.polygons_transformed.count(1);
        metrics.transform_timer.stop(transform_start);

        let (uv_a, uv_b, uv_c) = (tri.a.uv_fixed(), tri.b.uv_fixed(), tri.c.uv_fixed());

        let draw_start = black_box(TIMER2_COUNT.read());

        let tex = [
            &stage.textures[tri.tex_m0 as usize],
            &stage.textures[tri.tex_m1 as usize],
        ];

        let clip_start = metrics.clip_timer.start();
        fb.render_tri(a, b, c, uv_a, uv_b, uv_c, tex, Color(tri.color), metrics);
        metrics.clip_timer.stop(clip_start);
    }
}
