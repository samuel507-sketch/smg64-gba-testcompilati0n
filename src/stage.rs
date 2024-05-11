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
            static DATA: Align<[u8; 832056]> = Align(*include_bytes!("../processed/castle.data"));
            bytemuck::from_bytes::<common::stages::Castle>(&DATA.0[..]).as_stage()
        }
        StageId::BobombBattlefield => {
            static DATA: Align<[u8; 520756]> =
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

    struct PointBuf {
        is_visible: [bool; MAX_POINTS],
        entries: [Vec3<i16>; MAX_POINTS],
    }

    const MAX_POINTS: usize = 4096;
    #[link_section = ".ewram"]
    static POINTS: GlobalState<PointBuf> = GlobalState::new(PointBuf {
        is_visible: [false; MAX_POINTS],
        entries: [Vec3::new(0, 0, 0); MAX_POINTS],
    });
    let points = unsafe { POINTS.get_mut_unchecked() };

    let transform_start = metrics.transform_timer.start();

    // Reset points buffer
    points.is_visible.fill(false);

    // Mark vertices according to visibility
    for e in axis.iter().rev() {
        if Fp::from_i32(e.axis_test as i32) / Fp::from_i32(256) < *axis_test {
            continue;
        }

        let tri = unsafe { &stage.tris.get_unchecked(e.tri_idx as usize) };

        let (a, b, c) = (
            index(&stage.points, tri.a.point as usize).pos_fixed(),
            index(&stage.points, tri.b.point as usize).pos_fixed(),
            index(&stage.points, tri.c.point as usize).pos_fixed(),
        );

        // Cull the triangle if we're behind it
        if (a - cam_output.camera.pos).dot(tri.norm) > Fp::zero() {
            continue;
        }

        points.is_visible[tri.a.point as usize] = true;
        points.is_visible[tri.b.point as usize] = true;
        points.is_visible[tri.c.point as usize] = true;
    }

    // Transform vertices
    for (i, p) in stage.points.iter().enumerate() {
        if *index(&points.is_visible, i) {
            let pos = p.pos_fixed();
            points.entries[i] = cam_output
                .to_screen
                .transform(pos)
                .map(|e| e.shl(6).int() as i16);
            metrics.points_transformed.count(1);
        }
    }

    metrics.transform_timer.stop(transform_start);

    for e in axis.iter().rev() {
        if Fp::from_i32(e.axis_test as i32) / Fp::from_i32(256) < *axis_test {
            continue;
        }

        let tri = unsafe { &stage.tris.get_unchecked(e.tri_idx as usize) };

        if !*index(&points.is_visible, tri.a.point as usize)
            || !*index(&points.is_visible, tri.b.point as usize)
            || !*index(&points.is_visible, tri.c.point as usize)
        {
            continue;
        }

        let a = index(&points.entries, tri.a.point as usize).map(|e| Fp::from_i32(e as i32).shr(6));
        let b = index(&points.entries, tri.b.point as usize).map(|e| Fp::from_i32(e as i32).shr(6));
        let c = index(&points.entries, tri.c.point as usize).map(|e| Fp::from_i32(e as i32).shr(6));

        let (uv_a, uv_b, uv_c) = (tri.a.uv_fixed(), tri.b.uv_fixed(), tri.c.uv_fixed());

        let draw_start = black_box(TIMER2_COUNT.read());

        let fill = if tri.color & 0x8000 != 0 {
            Fill::Texture(
                index(&stage.textures, tri.tex_m0 as usize),
                index(&stage.textures, tri.tex_m1 as usize),
            )
        } else {
            Fill::Flat(tri.color)
        };

        let clip_start = metrics.clip_timer.start();
        fb.render_tri(a, b, c, uv_a, uv_b, uv_c, fill, metrics);
        metrics.clip_timer.stop(clip_start);
    }
}
