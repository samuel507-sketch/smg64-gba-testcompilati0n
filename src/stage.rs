use super::*;

use common::AreaHeader;

#[inline]
pub fn load(id: StageId) -> Stage<'static> {
    match id {
        StageId::Castle => stage!("pc.data"),
        StageId::CastleInterior => stage!("pc_interior.data"),
        StageId::CastleBasement => stage!("pc_basement.data"),
        StageId::CastleCourtyard => stage!("pc_courtyard.data"),
        StageId::BobombBattlefield => stage!("bob.data"),
        StageId::CoolCoolMountain => stage!("ccm.data"),
        StageId::WhompsFortress => stage!("wf.data"),
        StageId::JollyRogerBay => stage!("jrb.data"),
        StageId::BowserInTheDarkWorld => stage!("dw.data"),
        StageId::PeachsSlide => stage!("pss.data"),
        StageId::TallTallMountain => stage!("ttm.data"),
        StageId::TickTockClock => stage!("ttc.data"),
    }
}

pub struct BillboardEntry<'a> {
    pub billboard: &'a Billboard,
    pub texture: &'a Texture,
    pub remap_lut: Option<&'a [u8; 256]>,
    pub is_angled: bool,
    pub next: u16,
}

pub const MAX_POINTS: usize = 3072;
pub const BIN_COUNT: usize = 128;
pub const MAX_TRIS: usize = 3072;

const BIN_END: u16 = 0xFFFF;

#[inline(never)]
#[cfg_attr(platform = "gba", link_section = ".fast_text")]
#[cfg_attr(platform = "gba", instruction_set(arm::a32))]
pub fn render<E: Env>(scene: &mut Scene, fb: Fb<E>, config: &Config, metrics: &Metrics) {
    let cam_output = scene.camera.to_output::<E>();

    #[derive(Copy, Clone)]
    pub struct GeneratedTri {
        pub verts: [ModelVert; 3],
        pub tex: *const Texture,
        pub color: u16,
    }

    unsafe impl Send for GeneratedTri {}
    unsafe impl Sync for GeneratedTri {}

    impl GeneratedTri {
        pub const fn zero() -> Self {
            Self {
                verts: [ModelVert::zero(); 3],
                tex: core::ptr::null(),
                color: 0,
            }
        }
    }

    struct FrameBuf {
        points: [(Vec3<F32>, u8); MAX_POINTS],
        // (triangle index, next_bin_idx)
        tris: [(GeneratedTri, u16); MAX_TRIS],
        // (tri_idx, figure_idx, billboard_idx)
        sorted_bins: [(u16, Option<Id<Figure>>, u16); BIN_COUNT],
    }

    #[link_section = ".ewram"]
    static FRAME: GlobalState<FrameBuf> = GlobalState::new(FrameBuf {
        points: [(Vec3::new(F32::zero(), F32::zero(), F32::zero()), 0); MAX_POINTS],
        tris: [(GeneratedTri::zero(), 0); MAX_TRIS],
        sorted_bins: [(BIN_END, None, BIN_END); BIN_COUNT],
    });
    let frame = unsafe { FRAME.get_mut_unchecked() };

    // Mark vertices according to visibility
    let cull_start = metrics.cull_timer.start();

    let mut max_tri = 0;

    for set_idx in scene.stage.segment_sets[scene.segment_set as usize].to_range() {
        let axes = index(
            &scene.stage.segment_tris,
            *index(&scene.stage.segment_set_segments, set_idx) as usize,
        );
        let (axis, _, axis_test) = util::closest_axis(axes, &cam_output);
        for ordered_tri in axis.to_range().map(|idx| index(&scene.stage.tri_axes, idx)) {
            if ordered_tri.axis_offset.cast() > -axis_test {
                break;
            }

            let tri = index(&scene.stage.tris, ordered_tri.tri_idx as usize);
            let out_tri = &mut index_mut(&mut frame.tris, max_tri).0;

            let get_point = |point: u16| index(&scene.stage.points, point as usize).pos_fixed();

            let a = get_point(tri.a.point);

            // Cull the triangle if we're behind it
            if (a - cam_output.camera.pos).dot(tri.norm_fixed()) >= F32::zero() {
                metrics.backface_culls.count(1);
                continue;
            }

            index_mut(&mut frame.points, tri.a.point as usize).1 = 0;
            index_mut(&mut frame.points, tri.b.point as usize).1 = 0;
            index_mut(&mut frame.points, tri.c.point as usize).1 = 0;

            out_tri.verts[0] = tri.a;
            out_tri.verts[1] = tri.b;
            out_tri.verts[2] = tri.c;

            if tri.surface.is(SurfaceKind::AnimateUV) {
                let uv_offset = ((tri.uv_anim_fixed() * scene.time) % F32::from_int(32))
                    .map(|e| e.conv().cast());
                out_tri.verts[0].uv += uv_offset;
                out_tri.verts[1].uv += uv_offset;
                out_tri.verts[2].uv += uv_offset;
            }

            let is_underwater = scene.water_level.map_or(false, |wl| {
                let b = get_point(tri.b.point);
                let c = get_point(tri.c.point);

                let max_z = a.z.max(b.z).max(c.z);
                if scene.camera_underwater {
                    max_z >= wl
                } else {
                    max_z < wl
                }
            });

            out_tri.tex = if is_underwater {
                index(scene.stage.textures, tri.tex_water as usize)
            } else {
                index(scene.stage.textures, tri.tex_id as usize)
            };

            out_tri.color = if DEBUG_COLLISION {
                let player_pos = scene
                    .entities
                    .join(&*scene.pos_store)
                    .get(scene.player_id)
                    .unwrap();
                if scene
                    .stage
                    .tris_indices_at(player_pos.xy())
                    .any(|x| x == ordered_tri.tri_idx)
                {
                    0x01
                } else {
                    tri.color
                }
            } else {
                tri.color
            };

            #[cfg(any(debug_assertions, not(feature = "gotta_go_fast")))]
            assert!(max_tri + 1 < MAX_TRIS);
            max_tri += 1;
        }
    }
    metrics.cull_timer.stop(cull_start);

    metrics.input_points.count(scene.stage.points.len());

    // Transform vertices to screen space
    let transform_start = metrics.transform_timer.start();
    for point_idx in 0..scene.stage.points.len() {
        // Transform vertices to screen space, compute clip code
        let out_point = index_mut(&mut frame.points, point_idx);
        if out_point.1 == 0 {
            let pos = index(&scene.stage.points, point_idx).pos_fixed();
            cam_output
                .to_screen
                .transform_with_clip_fast(&pos, out_point);
            metrics.points_transformed.count(1);
        }
    }
    let mut max_point = scene.stage.points.len();

    // Sort in figures that use stage rendering
    for figure in scene.entities.join(&scene.figure_store) {
        if !figure.use_stage_rendering {
            continue;
        }

        let to_screen = figure.transform.apply(&cam_output.to_screen);

        let model = figure::load(figure.model_id);

        for (idx, point) in model.points.iter().enumerate() {
            to_screen.transform_with_clip_fast(
                &point.pos_fixed(),
                index_mut(&mut frame.points, max_point + idx),
            );
        }

        for tri in model.tris {
            let offset_vert = |vert: ModelVert| ModelVert {
                point: vert.point + max_point as u16,
                ..vert
            };
            unsafe {
                let out_tri = &mut index_mut(&mut frame.tris, max_tri).0;
                max_tri += 1;

                out_tri.verts[0] = offset_vert(tri.a);
                out_tri.verts[1] = if figure.flip_tris {
                    offset_vert(tri.c)
                } else {
                    offset_vert(tri.b)
                };
                out_tri.verts[2] = if figure.flip_tris {
                    offset_vert(tri.b)
                } else {
                    offset_vert(tri.c)
                };
                out_tri.tex = model.textures.get_unchecked(tri.tex_id as usize);
                out_tri.color = tri.color;
            }
        }

        max_point += model.points.len();
    }
    metrics.transform_timer.stop(transform_start);

    let sort_start = metrics.sort_timer.start();
    frame.sorted_bins.fill((BIN_END, None, BIN_END));

    let mut z_to_index = |z: F32| {
        const PREC: u32 = 2;
        const MAX_REAL_DIST: f32 = 256.0;
        const MAX_ACTUAL_DIST: usize = 512;

        // Generate a LUT that maps a z coordinate to a sort bin index
        const fn gen_lut() -> [u16; MAX_ACTUAL_DIST << PREC] {
            let mut lut = [0u16; MAX_ACTUAL_DIST << PREC];
            let mut i = 0;
            while i < lut.len() {
                const fn curve(x: f32) -> f32 {
                    1.0 - (1.0 - x) * (1.0 - x) * (1.0 - x)
                }

                let bin = BIN_COUNT as f32
                    - BIN_COUNT as f32 * curve(i as f32 / (1 << PREC) as f32 / MAX_REAL_DIST);
                lut[i] = if bin < 0.0 {
                    0
                } else if bin >= BIN_COUNT as f32 {
                    BIN_COUNT as u16 - 1
                } else {
                    bin as u16
                };
                i += 1;
            }
            lut
        }

        let lut = const { gen_lut() };

        *index(&lut, z.to_raw::<8>().max(0) as usize >> (8 - PREC)) as usize
    };

    // Sort stage triangles into depth bins
    // Also, subdivide triangles if required
    let mut p = 0;
    let mut cycle = 0;
    while p < max_tri {
        let tri = &mut index_mut(&mut frame.tris, p).0;

        let ((a, a_clip), (b, b_clip), (c, c_clip)) = (
            *index(&frame.points, tri.verts[0].point as usize),
            *index(&frame.points, tri.verts[1].point as usize),
            *index(&frame.points, tri.verts[2].point as usize),
        );

        // If at least one of the clipping planes obscures all of the points, skip the triangle
        if a_clip & b_clip & c_clip != 0 {
            p += 1;
            cycle = 0;
            metrics.unculled_but_clipped.count(1);
            continue;
        }

        #[inline]
        fn should_subdivide_range<E: Env>(min_z: F32, max_z: F32, config: &Config) -> bool {
            true
                // Relative test
                && max_z - min_z > (min_z.max(F32::zero()) + F32::from_f32(3.0)) * F32::from_f32(E::MAX_WARP)
                // Don't need to subdivide, textureless polygons don't experience texture warping
                && config.textures
        }

        let (min_z, max_z) = (a.z.min(b.z).min(c.z), a.z.max(b.z).max(c.z));

        // A shortcut! Taking the maximum z difference allows us to early-out on the subdivision work, since
        // subdivision for the whole polygon will always pass if any of the edges pass.
        // TODO: It would probably be faster to just check each edge in turn within one iteration?!
        let any_subdivide = should_subdivide_range::<E>(min_z, max_z, config);
        if any_subdivide {
            // Cycle edges. We do this so that each iteration we're checking another edge
            let (old_a, old_b, old_c) = (tri.verts[0], tri.verts[1], tri.verts[2]);
            tri.verts[0] = old_c;
            tri.verts[1] = old_a;
            tri.verts[2] = old_b;

            let should_subdivide = should_subdivide_range::<E>(a.z.min(b.z), a.z.max(b.z), config);
            if should_subdivide {
                metrics.polygons_subdivided.count(1);

                #[cfg(any(debug_assertions, not(feature = "gotta_go_fast")))]
                {
                    assert!(max_point < MAX_POINTS);
                    assert!(max_tri < MAX_TRIS);
                }

                // We've found a subdivide, so we need to reset the cycle counter since we're changing our own triangle
                cycle = 0;
                let ab = ModelVert {
                    point: max_point as u16,
                    uv: (old_a.uv + old_b.uv).map(|e| e >> 1),
                };

                // Replace vertex of old tri
                tri.verts[2] = ab;

                // Add new tri
                {
                    let tex = tri.tex;
                    let color = tri.color;
                    let out_tri = &mut index_mut(&mut frame.tris, max_tri).0;
                    out_tri.verts[0] = old_b;
                    out_tri.verts[1] = old_c;
                    out_tri.verts[2] = ab;
                    out_tri.tex = tex;
                    out_tri.color = color;
                    max_tri += 1;
                }

                // Add new vertices
                let ab_pos = (a + b).map(|e| e >> 1);
                *index_mut(&mut frame.points, max_point) = (ab_pos, view_clip(ab_pos));
                max_point += 1;
            }
        } else {
            // Fast path: if none of the edges needed subdivision or clipping, we can skip straight to the end.
            cycle = 3;
        }

        // If we're finally finished with the triangle, we insert it into a depth bin
        if cycle == 3 {
            // Assign a single depth to the triangle
            let z = z_to_index(max_z);
            match index_mut(&mut frame.sorted_bins, z) {
                (s, _, _) if *s == BIN_END => {
                    *s = p as u16;
                    index_mut(&mut frame.tris, p).1 = BIN_END;
                }
                (next, _, _) => {
                    index_mut(&mut frame.tris, p).1 = *next as u16;
                    *next = p as u16;
                }
            }

            p += 1;
            cycle = 0;
        } else {
            cycle += 1;
        }
    }

    // Sort figures into depth bins
    for (entity_id, pos, figure, figure_id) in scene.entities.join((
        &*scene.entities,
        &*scene.pos_store,
        &mut scene.figure_store,
        ecs::Ids::<Figure>::new(),
    )) {
        if figure.use_stage_rendering {
            continue;
        }

        const FIGURE_VD: F32 = F32::from_f32(50.0);

        let figure_mid = Vec3::unit_z() * F32::from_f32(0.4);
        let (view_pos, clip) = cam_output.to_screen.transform_with_clip(**pos + figure_mid);
        // Skip figures outside of the view frustum
        // TODO: Take figure size into account!
        if (clip != 0 || view_pos.z > FIGURE_VD) && scene.player_id != Some(entity_id) {
            continue;
        }
        let z = z_to_index(view_pos.z);

        match index_mut(&mut frame.sorted_bins, z) {
            (_, next, _) if *next == None => {
                *next = Some(figure_id);
                figure.next = None;
            }
            (_, next, _) => {
                figure.next = *next;
                *next = Some(figure_id);
            }
        }
    }

    // Generate billboard data
    let mut billboards = ArrayVec::<_, 32>::new();
    for billboard in scene.stage.billboards {
        #[cfg(not(feature = "gotta_go_fast"))]
        assert!(!billboards.is_full());
        unsafe {
            billboards.push_unchecked(stage::BillboardEntry {
                billboard,
                texture: index(scene.stage.textures, billboard.tex_id as usize),
                remap_lut: None,
                is_angled: true,
                next: 0,
            });
        }
    }
    for particle in &scene.particles.particles {
        let (tex_id, remap_lut) = match particle.kind {
            ParticleKind::Dust => (TextureId::Dust, Some(&color_constants().remaps[3])),
            ParticleKind::Sparkle => (TextureId::Sparkle, None),
        };
        #[cfg(not(feature = "gotta_go_fast"))]
        assert!(!billboards.is_full());
        unsafe {
            billboards.push_unchecked(stage::BillboardEntry {
                billboard: &particle.billboard,
                texture: texture::load(tex_id),
                remap_lut,
                is_angled: false,
                next: 0,
            });
        }
    }

    // Sort billboards into depth bins
    for i in 0..billboards.len() {
        let wpos = index(&*billboards, i).billboard.origin.pos_fixed();

        // TODO: Save this information for later to reduce draw cost!
        let view_pos = cam_output.to_screen.transform(wpos);
        let z = z_to_index(view_pos.z);

        let billboard = index_mut(&mut billboards, i);
        match index_mut(&mut frame.sorted_bins, z) {
            (_, _, s) if *s == BIN_END => {
                *s = i as u16;
                billboard.next = BIN_END;
            }
            (_, _, next) => {
                billboard.next = *next as u16;
                *next = i as u16;
            }
        }
    }
    metrics.sort_timer.stop(sort_start);

    // Only draw objects within the view distance
    let max_bin = if let Some(vd) = config.view_distance {
        frame
            .sorted_bins
            .len()
            .saturating_sub((F32::from_int(BIN_COUNT as i32) * vd).int() as usize)
    } else {
        0
    };

    // Iterate through bins
    for (stage_bin, figure_bin, billboard_bin) in frame.sorted_bins[max_bin..].iter() {
        // Draw figures from bin
        let mut next = *figure_bin;
        while let Some(figure_id) = next {
            // SAFETY: Id<Figure> was generated in this method so much be valid
            let figure = unsafe { scene.figure_store.get(figure_id) };
            next = figure.next;

            if let Some(shadow_pos) = figure.shadow {
                let sz = F16::from_f32(0.2);
                let billboard = Billboard {
                    origin: ModelPoint::from_fixed(shadow_pos),
                    bounds_min: Vec2::new(-sz, -sz),
                    bounds_max: Vec2::new(sz, sz),
                    angle: F32::from_f32(TAU * 0.25),
                    tex_id: 0,
                    color: 0,
                    _pad: 0,
                };
                billboard::draw(
                    &billboard,
                    &cam_output.to_screen,
                    &cam_output,
                    texture::load(TextureId::Shadow),
                    Some(&color_constants().remaps[0]),
                    true,
                    fb,
                    config,
                    metrics,
                );
            }

            let model = figure::load(figure.model_id);
            figure::render(
                figure.model_id,
                &model,
                figure
                    .points
                    .as_deref()
                    .unwrap_or_else(|| &model.points[..model.points_per_keyframe()]),
                &figure.transform,
                figure.flip_tris,
                &cam_output,
                fb,
                config,
                metrics,
            );
        }

        // Draw billboards from bin
        let mut next = *billboard_bin;
        while next != BIN_END {
            let entry = index(&billboards, next as usize);
            next = entry.next;

            billboard::draw(
                &entry.billboard,
                &cam_output.to_screen,
                &cam_output,
                entry.texture,
                entry.remap_lut,
                entry.is_angled,
                fb,
                config,
                metrics,
            );
        }

        // Draw stage triangles from bin
        let mut next = *stage_bin;
        let mut tri_fetch_start = metrics.tri_fetch_timer.start();
        while next != BIN_END {
            let tri;
            let old_next = next;
            (tri, next) = *index(&frame.tris, next as usize);

            let (a, a_clip) = *index(&frame.points, tri.verts[0].point as usize);
            let (b, b_clip) = *index(&frame.points, tri.verts[1].point as usize);
            let (c, c_clip) = *index(&frame.points, tri.verts[2].point as usize);

            metrics.tri_fetch_timer.stop(tri_fetch_start);
            fb.render_tri(
                a,
                b,
                c,
                tri.verts[0].uv_fixed(),
                tri.verts[1].uv_fixed(),
                tri.verts[2].uv_fixed(),
                a_clip | b_clip | c_clip,
                FillData {
                    color: tri.color,
                    tex: unsafe { &*tri.tex },
                },
                tri.verts[0].point,
                config,
                metrics,
            );
            tri_fetch_start = metrics.tri_fetch_timer.start();
        }
        metrics.tri_fetch_timer.stop(tri_fetch_start);
    }

    frame.points[0..max_point]
        .iter_mut()
        .for_each(|(_, mask)| *mask = 0xFF);
}
