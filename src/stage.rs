use super::*;

#[derive(Copy, Clone, PartialEq)]
pub enum StageId {
    Castle,
    BobombBattlefield,
    WhompsFortress,
    CastleInterior,
    CoolCoolMountain,
    JollyRogerBay,
    BowserInTheDarkWorld,
    LarryStage,
    PeachsSlide,
    TallTallMountain,
}

pub fn load(id: StageId) -> StageState {
    let data = match id {
        StageId::Castle => {
            static DATA: Align<[u8; 346732]> =
                Align(*include_bytes!("../processed/castle_exterior.data"));
            bytemuck::from_bytes::<common::stages::Castle>(&DATA.0[..]).as_stage()
        }
        StageId::CastleInterior => {
            static DATA: Align<[u8; 176136]> =
                Align(*include_bytes!("../processed/castle_interior.data"));
            bytemuck::from_bytes::<common::stages::CastleInterior>(&DATA.0[..]).as_stage()
        }
        StageId::BobombBattlefield => {
            static DATA: Align<[u8; 307216]> = Align(*include_bytes!("../processed/bob.data"));
            bytemuck::from_bytes::<common::stages::BobombBattlefield>(&DATA.0[..]).as_stage()
        }
        StageId::WhompsFortress => {
            static DATA: Align<[u8; 298696]> = Align(*include_bytes!("../processed/fortress.data"));
            bytemuck::from_bytes::<common::stages::WhompsFortress>(&DATA.0[..]).as_stage()
        }
        StageId::CoolCoolMountain => {
            static DATA: Align<[u8; 310344]> = Align(*include_bytes!("../processed/ccm.data"));
            bytemuck::from_bytes::<common::stages::CoolCoolMountain>(&DATA.0[..]).as_stage()
        }
        StageId::JollyRogerBay => {
            static DATA: Align<[u8; 285580]> = Align(*include_bytes!("../processed/jrb.data"));
            bytemuck::from_bytes::<common::stages::JollyRogerBay>(&DATA.0[..]).as_stage()
        }
        StageId::BowserInTheDarkWorld => {
            static DATA: Align<[u8; 327280]> =
                Align(*include_bytes!("../processed/dark_world.data"));
            bytemuck::from_bytes::<common::stages::BowserInTheDarkWorld>(&DATA.0[..]).as_stage()
        }
        StageId::LarryStage => {
            static DATA: Align<[u8; 158716]> =
                Align(*include_bytes!("../processed/LarryStage.data"));
            bytemuck::from_bytes::<common::stages::LarryStage>(&DATA.0[..]).as_stage()
        }
        StageId::PeachsSlide => {
            static DATA: Align<[u8; 210888]> =
                Align(*include_bytes!("../processed/peachs_slide.data"));
            bytemuck::from_bytes::<common::stages::PeachsSlide>(&DATA.0[..]).as_stage()
        }
        StageId::TallTallMountain => {
            static DATA: Align<[u8; 323736]> = Align(*include_bytes!("../processed/ttm.data"));
            bytemuck::from_bytes::<common::stages::TallTallMountain>(&DATA.0[..]).as_stage()
        }
    };

    StageState {
        textures: Textures::new(data.textures),
        data,
    }
}

pub struct StageState {
    pub textures: Textures<'static>,
    pub data: Stage<'static>,
}

impl core::ops::Deref for StageState {
    type Target = Stage<'static>;
    fn deref(&self) -> &Self::Target {
        &self.data
    }
}

pub struct BillboardEntry<'a> {
    pub billboard: &'a Billboard,
    pub textures: Textures<'a>,
    pub remap_lut: Option<&'a [u8; 256]>,
    pub is_angled: bool,
    pub next: u16,
}

const BIN_END: u16 = 0xFFFF;

#[inline(never)]
#[link_section = ".fast_text"]
#[instruction_set(arm::a32)]
pub fn render(scene: &mut Scene, fb: Fb, config: &Config, metrics: &Metrics) {
    let cam_output = scene.camera.to_output();

    let (axis, _, axis_test) = util::closest_axis(&scene.stage.axes, &cam_output);

    #[derive(Copy, Clone)]
    pub struct GeneratedTri {
        pub a: ModelVert,
        pub b: ModelVert,
        pub c: ModelVert,
        pub tex_m0: u16,
        pub tex_m1: u16,
        pub color: u16,
        pub clip_mask: u8,
    }

    impl GeneratedTri {
        pub const fn zero() -> Self {
            Self {
                a: ModelVert {
                    point: 0,
                    uv: Vec2::new(0, 0),
                },
                b: ModelVert {
                    point: 0,
                    uv: Vec2::new(0, 0),
                },
                c: ModelVert {
                    point: 0,
                    uv: Vec2::new(0, 0),
                },
                tex_m0: 0,
                tex_m1: 0,
                color: 0,
                clip_mask: 0,
            }
        }
    }

    struct PointBuf {
        entries: [(Vec3<F32>, u8); MAX_POINTS],
        // (triangle index, next_bin_idx)
        tris: [(GeneratedTri, u16); MAX_TRIS],
        // (tri_idx, figure_idx, billboard_idx)
        sorted_bins: [(u16, Option<Id<Figure>>, u16); BIN_COUNT],
    }

    const MAX_POINTS: usize = 1536;
    const BIN_COUNT: usize = 1024;
    const MAX_TRIS: usize = 1536;
    const IS_ACTIVE: u8 = 0;
    const IS_INACTIVE: u8 = 0xFF;
    #[link_section = ".ewram"]
    static POINTS: GlobalState<PointBuf> = GlobalState::new(PointBuf {
        entries: [(Vec3::new(F32::zero(), F32::zero(), F32::zero()), 0); MAX_POINTS],
        tris: [(GeneratedTri::zero(), 0); MAX_TRIS],
        sorted_bins: [(BIN_END, None, BIN_END); BIN_COUNT],
    });
    let points = unsafe { POINTS.get_mut_unchecked() };

    // Mark vertices according to visibility
    let cull_start = metrics.cull_timer.start();

    let mut max_tri = 0;
    for e in axis {
        if F32::from_int(e.axis_test as i32) / F32::from_int(256) < axis_test {
            break;
        }

        let tri = unsafe { &scene.stage.tris.get_unchecked(e.tri_idx as usize) };

        // Cull the triangle if we're behind it
        let (a, b, c) = (
            index(&scene.stage.points, tri.a.point as usize)
                .pos_fixed()
                .map(from_fp),
            index(&scene.stage.points, tri.b.point as usize)
                .pos_fixed()
                .map(from_fp),
            index(&scene.stage.points, tri.c.point as usize)
                .pos_fixed()
                .map(from_fp),
        );
        if (a - cam_output.camera.pos).dot(tri.norm_fixed().map(from_fp)) > F32::zero() {
            metrics.backface_culls.count(1);
            continue;
        }

        // Cull the triangle if we're out of range
        if let Some(vd) = config.view_distance {
            let in_range = |vd: i32, p: Vec3<F32>| {
                p.xy().distance_squared(cam_output.camera.pos.xy()) < F32::from_int(vd.pow(2))
            };

            if !(in_range(vd, a) || in_range(vd, b) || in_range(vd, c)) {
                continue;
            }
        }

        unsafe {
            points.entries.get_unchecked_mut(tri.a.point as usize).1 = IS_ACTIVE;
            points.entries.get_unchecked_mut(tri.b.point as usize).1 = IS_ACTIVE;
            points.entries.get_unchecked_mut(tri.c.point as usize).1 = IS_ACTIVE;

            let is_underwater = scene.water_level.map_or(false, |wl| {
                let max_z = a.z.max(b.z).max(c.z);
                if scene.camera_underwater {
                    max_z >= wl
                } else {
                    max_z < wl
                }
            });

            let (mut vert_a, mut vert_b, mut vert_c) = (tri.a, tri.b, tri.c);

            if tri.surface.is(SurfaceKind::AnimateUV) {
                let uv_offset = (tri.uv_anim_fixed().map(from_fp) * scene.time) % F32::one();
                // logln!("Time = {:?}, uv_anim = {:?}, offset = {:?}", scene.time,  tri.uv_anim_fixed(), uv_offset);
                vert_a.offset_uv(uv_offset.map(to_fp));
                vert_b.offset_uv(uv_offset.map(to_fp));
                vert_c.offset_uv(uv_offset.map(to_fp));
            }

            points.tris.get_unchecked_mut(max_tri).0 = GeneratedTri {
                a: vert_a,
                b: vert_b,
                c: vert_c,
                tex_m0: if is_underwater {
                    tri.tex_water
                } else {
                    tri.tex_m0
                },
                tex_m1: if is_underwater {
                    tri.tex_water
                } else {
                    tri.tex_m1
                },
                color: tri.color,
                clip_mask: 0,
            };
            #[cfg(any(debug_assetions, not(feature = "gotta_go_fast")))]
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
        if index(&points.entries, point_idx).1 == IS_ACTIVE {
            let pos = index(&scene.stage.points, point_idx)
                .pos_fixed()
                .map(from_fp);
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

    let z_to_index = |z: F32| (z.shl(2).int() as usize).clamp(0, BIN_COUNT);

    let sort_start = metrics.sort_timer.start();
    in_iwram(|| points.sorted_bins.fill((BIN_END, None, BIN_END)));

    // Sort stage triangles into depth bins
    // Also, subdivide triangles if required
    let mut max_point = scene.stage.points.len();
    let mut p = 0;
    let mut cycle = 0;
    while p < max_tri {
        let tri = index(&points.tris, p).0;

        let ((a, a_clip), (b, b_clip), (c, c_clip)) = (
            *index(&points.entries, tri.a.point as usize),
            *index(&points.entries, tri.b.point as usize),
            *index(&points.entries, tri.c.point as usize),
        );

        // If at least one of the clipping planes obscures all of the points, skip the triangle
        if a_clip & b_clip & c_clip != 0 {
            p += 1;
            cycle = 0;
            continue;
        }

        #[inline]
        fn should_subdivide_range(min_z: F32, max_z: F32, config: &Config) -> bool {
            true
                // Relative test
                && max_z - min_z > min_z.max(F32::zero()) + F32::from_f32(3.0)
                // Don't need to subdivide, textureless polygons don't experience texture warping
                && config.stage_textures
        }

        let (min_z, max_z) = (a.z.min(b.z).min(c.z), a.z.max(b.z).max(c.z));

        // A shortcut! Taking the maximum z difference allows us to early-out on the subdivision work, since
        // subdivision for the whole polygon will always pass if any of the edges pass.
        let any_subdivide = should_subdivide_range(min_z, max_z, config);
        if !any_subdivide {
            cycle = 3;
        } else {
            // Cycle edges. We do this so that each iteration we're checking another edge
            // TODO: It would probably be faster to just check each edge in turn within one iteration?!
            let tri_mut = unsafe { &mut points.tris.get_unchecked_mut(p).0 };
            let (old_a, old_b, old_c) = (tri_mut.a, tri_mut.b, tri_mut.c);
            tri_mut.a = old_c;
            tri_mut.b = old_a;
            tri_mut.c = old_b;

            let should_subdivide = should_subdivide_range(a.z.min(b.z), a.z.max(b.z), config);
            if should_subdivide {
                #[cfg(any(debug_assetions, not(feature = "gotta_go_fast")))]
                {
                    assert!(max_point + 1 < MAX_POINTS);
                    assert!(max_tri + 1 < MAX_TRIS);
                }

                // We've found a subdivide, so we need to reset the cycle counter since we're changing our own triangle
                cycle = 0;
                unsafe {
                    let ab = ModelVert {
                        point: max_point as u16,
                        uv: (tri.a.uv + tri.b.uv).map(|e| e / 2),
                    };

                    // Replace vertex of old tri
                    tri_mut.c = ab;

                    // Add new tri
                    points.tris.get_unchecked_mut(max_tri).0 = GeneratedTri {
                        a: old_b,
                        b: old_c,
                        c: ab,
                        tex_m0: tri.tex_m0,
                        tex_m1: tri.tex_m1,
                        color: tri_mut.color,
                        // TODO: Generate clip mask?
                        clip_mask: 0xFF,
                    };
                    max_tri += 1;

                    // Add new vertices
                    let ab_pos = (a + b).map(|e| e / 2);
                    *points.entries.get_unchecked_mut(max_point) = (ab_pos, view_clip(ab_pos));
                    max_point += 1;
                }
            }
        }

        // If we're finally finished with the triangle, we insert it into a depth bin
        if cycle == 3 {
            unsafe {
                points.tris.get_unchecked_mut(p).0.clip_mask = a_clip | b_clip | c_clip;
            }

            // Assign a single depth to the triangle
            let z = z_to_index(max_z);
            unsafe {
                match points.sorted_bins.get_unchecked_mut(z) {
                    (s, _, _) if *s == BIN_END => {
                        *s = p as u16;
                        points.tris.get_unchecked_mut(p).1 = BIN_END;
                    }
                    (next, _, _) => {
                        points.tris.get_unchecked_mut(p).1 = *next as u16;
                        *next = p as u16;
                    }
                }
            }

            p += 1;
            cycle = 0;
        } else {
            cycle += 1;
        }
    }

    // Sort figures into depth bins
    for (pos, figure, figure_id) in scene.entities.join((
        &*scene.pos_store,
        &mut scene.figure_store,
        ecs::Ids::<Figure>::new(),
    )) {
        // Cull the figure if we're out of range
        if let Some(vd) = config.view_distance {
            if pos.xy().distance_squared(cam_output.camera.pos.xy()) >= F32::from_int(vd.pow(2)) {
                continue;
            }
        }

        let (view_pos, clip) = cam_output.to_screen.transform_with_clip(**pos);
        // Skip figures outside of the view frustum
        // TODO: Take figure size into account!
        if clip != 0 {
            continue;
        }
        let z = z_to_index(view_pos.z);

        unsafe {
            match points.sorted_bins.get_unchecked_mut(z) {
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
    }

    // Generate billboard data
    let mut billboards = ArrayVec::<_, 32>::new();
    for billboard in scene.stage.billboards {
        billboards.push(stage::BillboardEntry {
            billboard,
            textures: scene.stage.textures,
            remap_lut: None,
            is_angled: true,
            next: 0,
        });
    }
    for particle in &scene.particles.particles {
        billboards.push(stage::BillboardEntry {
            billboard: &particle.billboard,
            textures: Textures::single(texture::load(TextureId::Dust)),
            remap_lut: Some(&color_constants().lighten),
            is_angled: false,
            next: 0,
        });
    }

    // Sort billboards into depth bins
    for i in 0..billboards.len() {
        let wpos = index(&*billboards, i)
            .billboard
            .origin
            .pos_fixed()
            .map(from_fp);

        // Cull the billboard if we're out of range
        if let Some(vd) = config.view_distance {
            if wpos.xy().distance_squared(cam_output.camera.pos.xy()) >= F32::from_int(vd.pow(2)) {
                continue;
            }
        }

        // TODO: Save this information for later!
        let (view_pos, clip) = cam_output.to_screen.transform_with_clip(wpos);
        // Skip billboard outside of the view frustum
        // TODO: Take billboard size into account!
        // if clip != 0 {
        //     continue;
        // }
        let z = z_to_index(view_pos.z);

        unsafe {
            let billboard = billboards.get_unchecked_mut(i);
            match points.sorted_bins.get_unchecked_mut(z) {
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
    }
    metrics.sort_timer.stop(sort_start);

    // Iterate through bins
    let mut tri_fetch_start = metrics.tri_fetch_timer.start();
    for (stage_bin, figure_bin, billboard_bin) in points.sorted_bins.iter().rev() {
        // Draw figures from bin
        let mut next = *figure_bin;
        while let Some(figure_id) = next {
            // SAFETY: Id<Figure> was generated in this method so much be valid
            let figure = unsafe { scene.figure_store.get(figure_id) };
            next = figure.next;

            metrics.tri_fetch_timer.stop(tri_fetch_start);

            if let Some(shadow_pos) = figure.shadow {
                let sz = 40;
                let billboard = Billboard {
                    origin: ModelPoint::from_fixed(shadow_pos.map(to_fp)),
                    bounds_min: Vec2::new(-sz, -sz),
                    bounds_max: Vec2::new(sz, sz),
                    angle: to_fp(F32::from_f32(TAU * 0.25)),
                    tex_m0: 0,
                    tex_m1: 0,
                    color: 0,
                };
                billboard::draw(
                    &billboard,
                    &cam_output.to_screen,
                    &cam_output,
                    F32::one(),
                    Textures::single(texture::load(TextureId::Shadow)),
                    Some(&color_constants().darken),
                    true,
                    fb,
                    config,
                    metrics,
                );
            }

            let model = figure::load(figure.model_id);
            figure::render(
                &model,
                figure.points.as_deref().unwrap_or_else(|| model.points),
                &figure.transform,
                figure.rescale,
                &cam_output,
                fb,
                config,
                metrics,
            );
            tri_fetch_start = metrics.tri_fetch_timer.start();
        }

        // Draw billboards from bin
        let mut next = *billboard_bin;
        while next != BIN_END {
            in_rom(|| {
                let entry = index(&billboards, next as usize);
                next = entry.next;

                billboard::draw(
                    &entry.billboard,
                    &cam_output.to_screen,
                    &cam_output,
                    F32::one(),
                    entry.textures,
                    entry.remap_lut,
                    entry.is_angled,
                    fb,
                    config,
                    metrics,
                );
            });
        }

        // Draw stage triangles from bin
        let mut next = *stage_bin;
        while next != BIN_END {
            let tri;
            let tri_idx = next;
            (tri, next) = *index(&points.tris, next as usize);

            let a = index(&points.entries, tri.a.point as usize).0;
            let b = index(&points.entries, tri.b.point as usize).0;
            let c = index(&points.entries, tri.c.point as usize).0;

            let (uv_a, uv_b, uv_c) = (
                tri.a.uv_fixed().map(from_fp),
                tri.b.uv_fixed().map(from_fp),
                tri.c.uv_fixed().map(from_fp),
            );

            // TODO: Precompute `TextureFill` data here, just point to it!
            let fill = if config.stage_textures {
                if tri.color & 0x8000 != 0 {
                    if config.double_hres {
                        Fill::TextureAlphaDouble(TextureFill {
                            textures: scene.stage.textures,
                            m0: tri.tex_m0 as usize,
                            m1: tri.tex_m1 as usize,
                            color: tri.color & 0xFF,
                        })
                    } else {
                        Fill::TextureAlpha(TextureFill {
                            textures: scene.stage.textures,
                            m0: tri.tex_m0 as usize,
                            m1: tri.tex_m1 as usize,
                            color: tri.color & 0xFF,
                        })
                    }
                } else {
                    if config.double_hres {
                        Fill::TextureDouble(TextureFill {
                            textures: scene.stage.textures,
                            m0: tri.tex_m0 as usize,
                            m1: tri.tex_m1 as usize,
                            color: tri.color & 0xFF,
                        })
                    } else {
                        Fill::Texture(TextureFill {
                            textures: scene.stage.textures,
                            m0: tri.tex_m0 as usize,
                            m1: tri.tex_m1 as usize,
                            color: tri.color & 0xFF,
                        })
                    }
                }
            } else {
                if tri.color & 0x8000 != 0 {
                    Fill::FlatAlpha(TextureFill {
                        textures: scene.stage.textures,
                        m0: tri.tex_m0 as usize,
                        m1: tri.tex_m1 as usize,
                        color: tri.color & 0xFF,
                    })
                } else {
                    Fill::Flat(TextureFill {
                        textures: scene.stage.textures,
                        m0: tri.tex_m0 as usize,
                        m1: tri.tex_m1 as usize,
                        color: tri.color & 0xFF,
                    })
                }
            };

            metrics.tri_fetch_timer.stop(tri_fetch_start);
            if tri.clip_mask == 0 {
                fb.render_tri_clipped(a, b, c, uv_a, uv_b, uv_c, fill, next, config, metrics);
            } else {
                fb.render_tri(
                    a,
                    b,
                    c,
                    uv_a,
                    uv_b,
                    uv_c,
                    tri.clip_mask,
                    fill,
                    next,
                    config,
                    metrics,
                );
            }
            tri_fetch_start = metrics.tri_fetch_timer.start();
        }
    }
    metrics.tri_fetch_timer.stop(tri_fetch_start);

    // Reset points buffer
    points.entries[0..max_point]
        .iter_mut()
        .for_each(|e| e.1 = IS_INACTIVE);
}
