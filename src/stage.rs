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
            static DATA: Align<[u8; 609948]> = Align(*include_bytes!("../processed/castle.data"));
            // static DATA: Align<[u8; 365588]> = Align(*include_bytes!("../processed/castle.data"));
            bytemuck::from_bytes::<common::stages::Castle>(&DATA.0[..]).as_stage()
        }
        StageId::BobombBattlefield => {
            static DATA: Align<[u8; 364304]> =
                Align(*include_bytes!("../processed/bobomb_battlefield.data"));
            bytemuck::from_bytes::<common::stages::BobombBattlefield>(&DATA.0[..]).as_stage()
        }
        StageId::CastleInterior => {
            static DATA: Align<[u8; 184736]> =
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
        is_active: [bool; MAX_POINTS],
        entries: [(Vec3<Fp>, u8); MAX_POINTS],
        // (triangle index, next_bin_idx)
        tris: [(u16, u16); MAX_TRIS],
        sorted_bins: [u16; 1024],
    }

    const MAX_POINTS: usize = 4096;
    const MAX_TRIS: usize = 1024;
    const BIN_END: u16 = 0xFFFF;
    #[link_section = ".ewram"]
    static POINTS: GlobalState<PointBuf> = GlobalState::new(PointBuf {
        is_active: [false; MAX_POINTS],
        entries: [(Vec3::new(Fp::zero(), Fp::zero(), Fp::zero()), 0); MAX_POINTS],
        tris: [(0, 0); MAX_TRIS],
        sorted_bins: [BIN_END; 1024],
    });
    let points = unsafe { POINTS.get_mut_unchecked() };

    // Reset points buffer
    points.is_active[0..stage.points.len()].fill(false);

    // Mark vertices according to visibility
    let cull_start = metrics.cull_timer.start();
    let mut max_point = 0;
    let mut max_tri = 0;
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

        let in_range = |p: Vec3<Fp>| {
            VIEW_DISTANCE.map_or(true, |vd| {
                p.xy().distance_squared(cam_output.camera.pos.xy()) < Fp::from_i32(vd.pow(2))
            })
        };

        // Cull the triangle if we're behind it or out of range
        if (a - cam_output.camera.pos).dot(tri.norm) > Fp::zero()
            || !(in_range(a) || in_range(b) || in_range(c))
        {
            continue;
        }

        unsafe {
            *points.is_active.get_unchecked_mut(tri.a.point as usize) = true;
            *points.is_active.get_unchecked_mut(tri.b.point as usize) = true;
            *points.is_active.get_unchecked_mut(tri.c.point as usize) = true;

            points.tris.get_unchecked_mut(max_tri).0 = e.tri_idx;
            max_tri += 1;
        }

        max_point = max_point.max(tri.a.point.max(tri.b.point).max(tri.c.point) as usize);
    }
    metrics.cull_timer.stop(cull_start);

    // Transform vertices to screen space
    let transform_start = metrics.transform_timer.start();
    for point_idx in 0..max_point + 1 {
        // Transform vertices to screen space, compute clip code
        if *index(&points.is_active, point_idx) {
            let pos = index(&stage.points, point_idx).pos_fixed();
            unsafe {
                cam_output
                    .to_screen
                    .transform_with_clip_fast(&pos, points.entries.get_unchecked_mut(point_idx));
            }
            metrics.points_transformed.count(1);
        }
    }
    metrics.transform_timer.stop(transform_start);

    // Sort triangles into bins based on depth
    points.sorted_bins.fill(BIN_END);
    for p in 0..max_tri {
        let tri_idx = index(&points.tris, p).0;

        let tri = unsafe { &stage.tris.get_unchecked(tri_idx as usize) };

        let (a, b, c) = (
            index(&points.entries, tri.a.point as usize).0.z,
            index(&points.entries, tri.b.point as usize).0.z,
            index(&points.entries, tri.c.point as usize).0.z,
        );

        // Assign a single depth to the triangle
        let z = (a.max(b).max(c).shl(2).int() as usize).clamp(0, points.sorted_bins.len()) as usize;

        unsafe {
            match points.sorted_bins.get_unchecked_mut(z) {
                s if *s == BIN_END => {
                    *s = p as u16;
                    points.tris.get_unchecked_mut(p).1 = BIN_END;
                }
                next => {
                    points.tris.get_unchecked_mut(p).1 = *next as u16;
                    *next = p as u16;
                }
            }
        }
    }

    for bin in points.sorted_bins.iter().rev() {
        let mut next = *bin;
        while next != BIN_END {
            let tri_idx;
            (tri_idx, next) = *index(&points.tris, next as usize);

            let tri = unsafe { &stage.tris.get_unchecked(tri_idx as usize) };

            if !(*index(&points.is_active, tri.a.point as usize)
                && *index(&points.is_active, tri.b.point as usize)
                && *index(&points.is_active, tri.c.point as usize))
            {
                continue;
            }

            let (a, a_clip) = *index(&points.entries, tri.a.point as usize);
            let (b, b_clip) = *index(&points.entries, tri.b.point as usize);
            let (c, c_clip) = *index(&points.entries, tri.c.point as usize);

            // If at least one of the clipping planes obscures all of the points, skip the triangle
            if a_clip & b_clip & c_clip != 0 {
                continue;
            }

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
                a, b, c, uv_a, uv_b, uv_c, a_clip, b_clip, c_clip, fill, tri_idx, metrics,
            );
        }
    }
}
