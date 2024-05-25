use super::*;

#[derive(Copy, Clone)]
pub enum StageId {
    Castle,
    BobombBattlefield,
    CastleInterior,
}

pub fn load(id: StageId) -> StageState {
    #[repr(align(4))]
    struct Align<T>(T);

    let data = match id {
        StageId::Castle => {
            static DATA: Align<[u8; 611904]> = Align(*include_bytes!("../processed/castle.data"));
            bytemuck::from_bytes::<common::stages::Castle>(&DATA.0[..]).as_stage()
        }
        StageId::BobombBattlefield => {
            static DATA: Align<[u8; 378192]> =
                Align(*include_bytes!("../processed/bobomb_battlefield.data"));
            bytemuck::from_bytes::<common::stages::BobombBattlefield>(&DATA.0[..]).as_stage()
        }
        StageId::CastleInterior => {
            static DATA: Align<[u8; 184752]> =
                Align(*include_bytes!("../processed/castle-interior.data"));
            bytemuck::from_bytes::<common::stages::CastleInterior>(&DATA.0[..]).as_stage()
        }
    };

    StageState {
        tex_cache: TextureCache::new(
            data.textures,
            [0, 1, 2, 3].map(|i| {
                NonNull::new(unsafe {
                    (0x0600_0000 as *mut u16)
                        .add(Fb::STRIDE * Fb::H)
                        .cast::<[u16; _]>()
                        .add(i)
                })
            }),
        ),
        data,
    }
}

pub struct StageState {
    pub tex_cache: TextureCache,
    pub data: Stage<'static>,
}

const TEXTURE_MAPPING: bool = true;
const VIEW_DISTANCE: Option<i32> = None;

#[link_section = ".iwram"]
#[inline(never)]
pub fn render(
    stage: &Stage<'static>,
    tex_cache: &TextureCache,
    cam_output: &CameraOutput,
    fb: Fb,
    metrics: &Metrics,
) {
    use draw::Tri;

    let (axis, _, axis_test) = util::closest_axis(&stage.axes, cam_output);

    struct PointBuf {
        is_computed: [bool; MAX_POINTS],
        entries: [(Vec3<i16>, u8); MAX_POINTS],
    }

    const MAX_POINTS: usize = 4096;
    #[link_section = ".ewram"]
    static POINTS: GlobalState<PointBuf> = GlobalState::new(PointBuf {
        is_computed: [false; MAX_POINTS],
        entries: [(Vec3::new(0, 0, 0), 0); MAX_POINTS],
    });
    let points = unsafe { POINTS.get_mut_unchecked() };

    // Reset points buffer
    points.is_computed.fill(false);

    // Mark vertices according to visibility
    let transform_start = metrics.transform_timer.start();
    for e in axis {
        if Fp::from_i32(e.axis_test as i32) / Fp::from_i32(256) < axis_test {
            continue;
        }

        let tri = unsafe { &stage.tris.get_unchecked(e.tri_idx as usize) };

        let (a, b, c) = (
            index(&stage.points, tri.a.point as usize).pos_fixed(),
            index(&stage.points, tri.b.point as usize).pos_fixed(),
            index(&stage.points, tri.c.point as usize).pos_fixed(),
        );

        let a_clip = clip_for(cam_output, a);
        let b_clip = clip_for(cam_output, b);
        let c_clip = clip_for(cam_output, c);

        let in_range = |p: Vec3<Fp>| {
            VIEW_DISTANCE.map_or(true, |vd| {
                p.xy().distance_squared(cam_output.camera.pos.xy()) < Fp::from_i32(vd.pow(2))
            })
        };

        // Cull the triangle if we're behind it
        if (a - cam_output.camera.pos).dot(tri.norm) > Fp::zero()
            || (!in_range(a) && !in_range(b) && !in_range(c))
            || a_clip & b_clip & c_clip != 0
        {
            continue;
        }

        // Transform vertices to screen space
        for (pos, point, clip) in [
            (a, tri.a.point as usize, a_clip),
            (b, tri.b.point as usize, b_clip),
            (c, tri.c.point as usize, c_clip),
        ] {
            if !index(&points.is_computed, point) {
                points.is_computed[point] = true;
                points.entries[point] = (
                    cam_output
                        .to_screen
                        .transform(pos)
                        .map(|e| e.shl(6).int() as i16),
                    clip,
                );
                metrics.points_transformed.count(1);
            }
        }
    }
    metrics.transform_timer.stop(transform_start);

    for e in axis {
        if Fp::from_i32(e.axis_test as i32) / Fp::from_i32(256) < axis_test {
            continue;
        }

        let tri = unsafe { &stage.tris.get_unchecked(e.tri_idx as usize) };

        if !*index(&points.is_computed, tri.a.point as usize)
            || !*index(&points.is_computed, tri.b.point as usize)
            || !*index(&points.is_computed, tri.c.point as usize)
        {
            continue;
        }

        let (a, a_clip) = index(&points.entries, tri.a.point as usize);
        let (b, b_clip) = index(&points.entries, tri.b.point as usize);
        let (c, c_clip) = index(&points.entries, tri.c.point as usize);

        let a = a.map(|e| Fp::from_i32(e as i32).shr(6));
        let b = b.map(|e| Fp::from_i32(e as i32).shr(6));
        let c = c.map(|e| Fp::from_i32(e as i32).shr(6));

        let (uv_a, uv_b, uv_c) = (tri.a.uv_fixed(), tri.b.uv_fixed(), tri.c.uv_fixed());

        let draw_start = black_box(TIMER2_COUNT.read());

        let fill = if tri.color & 0x8000 != 0 && TEXTURE_MAPPING {
            Fill::Texture(TextureFill {
                cache: tex_cache,
                m0: tri.tex_m0 as usize,
                m1: tri.tex_m1 as usize,
            })
        } else {
            Fill::Flat(FlatFill(tri.color))
        };

        fb.render_tri(
            a,
            b,
            c,
            uv_a,
            uv_b,
            uv_c,
            *a_clip,
            *b_clip,
            *c_clip,
            fill,
            e.tri_idx as u16,
            metrics,
        );
    }
}
