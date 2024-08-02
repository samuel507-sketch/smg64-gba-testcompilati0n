use super::*;

#[derive(Copy, Clone, PartialEq)]
pub enum StageId {
    Castle,
    BobombBattlefield,
    CastleInterior,
    CoolCoolMountain,
    JollyRogerBay,
    BowserInTheDarkWorld,
    LarryStage,
}

pub fn load(id: StageId) -> StageState {
    let data = match id {
        StageId::Castle => {
            static DATA: Align<[u8; 264900]> =
                Align(*include_bytes!("../processed/castle_exterior.data"));
            bytemuck::from_bytes::<common::stages::Castle>(&DATA.0[..]).as_stage()
        }
        StageId::CastleInterior => {
            static DATA: Align<[u8; 179056]> =
                Align(*include_bytes!("../processed/castle_interior.data"));
            bytemuck::from_bytes::<common::stages::CastleInterior>(&DATA.0[..]).as_stage()
        }
        StageId::BobombBattlefield => {
            static DATA: Align<[u8; 286196]> = Align(*include_bytes!("../processed/bob.data"));
            bytemuck::from_bytes::<common::stages::BobombBattlefield>(&DATA.0[..]).as_stage()
        }
        StageId::CoolCoolMountain => {
            static DATA: Align<[u8; 298068]> = Align(*include_bytes!("../processed/ccm.data"));
            bytemuck::from_bytes::<common::stages::CoolCoolMountain>(&DATA.0[..]).as_stage()
        }
        StageId::JollyRogerBay => {
            static DATA: Align<[u8; 231352]> = Align(*include_bytes!("../processed/jrb.data"));
            bytemuck::from_bytes::<common::stages::JollyRogerBay>(&DATA.0[..]).as_stage()
        }
        StageId::BowserInTheDarkWorld => {
            static DATA: Align<[u8; 324616]> =
                Align(*include_bytes!("../processed/dark_world.data"));
            bytemuck::from_bytes::<common::stages::BowserInTheDarkWorld>(&DATA.0[..]).as_stage()
        }
        StageId::LarryStage => {
            static DATA: Align<[u8; 150344]> =
                Align(*include_bytes!("../processed/LarryStage.data"));
            bytemuck::from_bytes::<common::stages::LarryStage>(&DATA.0[..]).as_stage()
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

pub struct FigureEntry<'a> {
    pub figure: &'a Figure<'static>,
    pub points: &'a [ModelPoint],
    pub transform: &'a Transform,
    pub pos: Vec3<Fp>,
    pub shadow: Option<Vec3<Fp>>,
    pub next: u16,
}

impl<'a> FigureEntry<'a> {
    pub fn new(
        figure: &'a Figure<'static>,
        points: &'a [ModelPoint],
        transform: &'a Transform,
        pos: Vec3<Fp>,
        shadow: Option<Vec3<Fp>>,
    ) -> Self {
        Self {
            figure,
            points,
            transform,
            pos,
            shadow,
            next: BIN_END,
        }
    }
}

pub struct BillboardEntry<'a> {
    pub texture: &'a Texture,
    pub pos: Vec3<Fp>,
    pub next: u16,
}

const BIN_END: u16 = 0xFFFF;

#[link_section = ".fast_text"]
#[optimize(size)]
#[inline(never)]
pub fn render(
    stage: &Stage<'static>,
    textures: Textures<'_>,
    cam_output: &CameraOutput,
    figures: &mut [FigureEntry],
    billboards: &mut [BillboardEntry],
    fb: Fb,
    config: &Config,
    metrics: &Metrics,
) {
    let (axis, _, axis_test) = util::closest_axis(&stage.axes, cam_output);

    struct PointBuf {
        entries: [(Vec3<Fp>, u8); MAX_POINTS],
        // (triangle index, next_bin_idx)
        tris: [(u16, u16); MAX_TRIS],
        // (tri_idx, figure_idx, billboard_idx)
        sorted_bins: [(u16, u16, u16); BIN_COUNT],
    }

    const MAX_POINTS: usize = 4096;
    const BIN_COUNT: usize = 1024;
    const MAX_TRIS: usize = 1024;
    const IS_ACTIVE: u8 = 0;
    const IS_INACTIVE: u8 = 0xFF;
    #[link_section = ".ewram"]
    static POINTS: GlobalState<PointBuf> = GlobalState::new(PointBuf {
        entries: [(Vec3::new(Fp::zero(), Fp::zero(), Fp::zero()), 0); MAX_POINTS],
        tris: [(0, 0); MAX_TRIS],
        sorted_bins: [(BIN_END, BIN_END, BIN_END); BIN_COUNT],
    });
    let points = unsafe { POINTS.get_mut_unchecked() };

    // Reset points buffer
    points.entries[0..stage.points.len()]
        .iter_mut()
        .for_each(|e| e.1 = IS_INACTIVE);

    // Mark vertices according to visibility
    let cull_start = metrics.cull_timer.start();

    let mut max_tri = 0;
    for e in axis {
        if Fp::from_i32(e.axis_test as i32) / Fp::from_i32(256) < axis_test {
            continue;
        }

        let tri = unsafe { &stage.tris.get_unchecked(e.tri_idx as usize) };

        // Cull the triangle if we're behind it
        let a = index(&stage.points, tri.a.point as usize).pos_fixed();
        if (a - cam_output.camera.pos).dot(tri.norm_fixed()) > Fp::zero() {
            metrics.backface_culls.count(1);
            continue;
        }

        // Cull the triangle if we're out of range
        if let Some(vd) = config.view_distance {
            let (b, c) = (
                index(&stage.points, tri.b.point as usize).pos_fixed(),
                index(&stage.points, tri.c.point as usize).pos_fixed(),
            );

            let in_range = |vd: i32, p: Vec3<Fp>| {
                p.xy().distance_squared(cam_output.camera.pos.xy()) < Fp::from_i32(vd.pow(2))
            };

            if !(in_range(vd, a) || in_range(vd, b) || in_range(vd, c)) {
                continue;
            }
        }

        unsafe {
            points.entries.get_unchecked_mut(tri.a.point as usize).1 = IS_ACTIVE;
            points.entries.get_unchecked_mut(tri.b.point as usize).1 = IS_ACTIVE;
            points.entries.get_unchecked_mut(tri.c.point as usize).1 = IS_ACTIVE;

            points.tris.get_unchecked_mut(max_tri).0 = e.tri_idx;
            max_tri += 1;
        }
    }
    metrics.cull_timer.stop(cull_start);

    metrics.input_points.count(stage.points.len());

    // Transform vertices to screen space
    let transform_start = metrics.transform_timer.start();
    for point_idx in 0..stage.points.len() {
        // Transform vertices to screen space, compute clip code
        if index(&points.entries, point_idx).1 == IS_ACTIVE {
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

    let z_to_index = |z: Fp| (z.shl(2).int() as usize).clamp(0, BIN_COUNT);

    let sort_start = metrics.sort_timer.start();
    points.sorted_bins.fill((BIN_END, BIN_END, BIN_END));

    // Sort stage triangles into depth bins
    for p in 0..max_tri {
        let tri_idx = index(&points.tris, p).0;

        let tri = unsafe { &stage.tris.get_unchecked(tri_idx as usize) };

        let (a, b, c) = (
            index(&points.entries, tri.a.point as usize).0.z,
            index(&points.entries, tri.b.point as usize).0.z,
            index(&points.entries, tri.c.point as usize).0.z,
        );

        // Assign a single depth to the triangle
        let z = z_to_index(a.max(b).max(c));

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
    }

    // Sort figures into depth bins
    for i in 0..figures.len() {
        let (view_pos, clip) = cam_output
            .to_screen
            .transform_with_clip(index(figures, i).pos);
        // Skip figures outside of the view frustum
        // TODO: Take figure size into account!
        if clip != 0 {
            continue;
        }
        let z = z_to_index(view_pos.z);

        unsafe {
            let figure = figures.get_unchecked_mut(i);
            match points.sorted_bins.get_unchecked_mut(z) {
                (_, s, _) if *s == BIN_END => {
                    *s = i as u16;
                    figure.next = BIN_END;
                }
                (_, next, _) => {
                    figure.next = *next as u16;
                    *next = i as u16;
                }
            }
        }
    }

    // Sort billboards into depth bins
    for i in 0..billboards.len() {
        let (view_pos, clip) = cam_output
            .to_screen
            .transform_with_clip(index(billboards, i).pos);
        // Skip billboard outside of the view frustum
        // TODO: Take billboard size into account!
        // if clip != 0 {
        //     continue;
        // }
        let z = z_to_index(view_pos.z);

        unsafe {
            let billboard = billboards.get_unchecked_mut(i);
            billboard.pos = view_pos;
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

    // let mut next_figure_z = figures.get(0).map(|f| f.z * 4);
    // let mut figure_idx = 0;

    // Iterate through bins
    let mut tri_fetch_start = metrics.tri_fetch_timer.start();
    for (stage_bin, figure_bin, billboard_bin) in points.sorted_bins.iter().rev() {
        // Draw figures from bin
        let mut next = *figure_bin;
        while next != BIN_END {
            let figure = index(&figures, next as usize);
            next = figure.next;

            if let Some(shadow) = figure.shadow {
                let shadow_scr = cam_output.to_screen.transform(shadow);
                fb.render_tri(
                    shadow_scr + Vec3::unit_y() * Fp::from_f32(0.7),
                    shadow_scr - Vec3::unit_x() * Fp::from_f32(0.7),
                    shadow_scr + Vec3::unit_x() * Fp::from_f32(0.7),
                    Vec2::zero(), // TODO
                    Vec2::zero(), // TODO
                    Vec2::zero(), // TODO
                    // TODO: Generate clip mask
                    0,
                    Fill::Flat(TextureFill {
                        textures,
                        m0: 0,
                        m1: 0,
                        color: color_constants().black as u16,
                    }),
                    color_constants().black as u16,
                    &config,
                    &metrics,
                );
            }

            metrics.tri_fetch_timer.stop(tri_fetch_start);
            figure::render(
                figure.figure,
                figure.points,
                figure.transform,
                cam_output,
                fb,
                config,
                metrics,
            );
            tri_fetch_start = metrics.tri_fetch_timer.start();
        }

        // Draw billboards from bin
        let mut next = *billboard_bin;
        while next != BIN_END {
            let billboard = index(&billboards, next as usize);
            next = billboard.next;

            let fill = Fill::TextureAlpha(TextureFill {
                textures: Textures::single(billboard.texture),
                m0: 0,
                m1: 0,
                color: 0,
            });

            let sz = Fp::from_i32(8);
            let tsz = Fp::from_i32(32);

            let v00 = (
                billboard.pos + Vec2::new(-sz, -sz),
                Vec2::new(Fp::zero(), tsz),
            );
            let v01 = (
                billboard.pos + Vec2::new(-sz, sz),
                Vec2::new(Fp::zero(), Fp::zero()),
            );
            let v10 = (billboard.pos + Vec2::new(sz, -sz), Vec2::new(tsz, tsz));
            let v11 = (
                billboard.pos + Vec2::new(sz, sz),
                Vec2::new(tsz, Fp::zero()),
            );

            let v00_clip = view_clip(v00.0);
            let v01_clip = view_clip(v01.0);
            let v10_clip = view_clip(v10.0);
            let v11_clip = view_clip(v11.0);

            fb.render_tri(
                v00.0,
                v10.0,
                v01.0,
                v00.1,
                v10.1,
                v01.1,
                v00_clip | v10_clip | v01_clip,
                fill,
                0,
                config,
                metrics,
            );
            fb.render_tri(
                v01.0,
                v10.0,
                v11.0,
                v01.1,
                v10.1,
                v11.1,
                v01_clip | v10_clip | v11_clip,
                fill,
                0,
                config,
                metrics,
            );
        }

        // Draw stage triangles from bin
        let mut next = *stage_bin;
        while next != BIN_END {
            let tri_idx;
            (tri_idx, next) = *index(&points.tris, next as usize);

            let tri = unsafe { &stage.tris.get_unchecked(tri_idx as usize) };

            let (a, a_clip) = *index(&points.entries, tri.a.point as usize);
            let (b, b_clip) = *index(&points.entries, tri.b.point as usize);
            let (c, c_clip) = *index(&points.entries, tri.c.point as usize);

            // If at least one of the clipping planes obscures all of the points, skip the triangle
            if a_clip & b_clip & c_clip != 0 {
                continue;
            }

            let (uv_a, uv_b, uv_c) = (tri.a.uv_fixed(), tri.b.uv_fixed(), tri.c.uv_fixed());

            // TODO: Precompute `TextureFill` data here, just point to it!
            let fill = if config.stage_textures {
                if tri.color & 0x8000 != 0 {
                    if config.double_hres {
                        Fill::TextureAlphaDouble(TextureFill {
                            textures,
                            m0: tri.tex_m0 as usize,
                            m1: tri.tex_m1 as usize,
                            color: tri.color & 0xFF,
                        })
                    } else {
                        Fill::TextureAlpha(TextureFill {
                            textures,
                            m0: tri.tex_m0 as usize,
                            m1: tri.tex_m1 as usize,
                            color: tri.color & 0xFF,
                        })
                    }
                } else {
                    if config.double_hres {
                        Fill::TextureDouble(TextureFill {
                            textures,
                            m0: tri.tex_m0 as usize,
                            m1: tri.tex_m1 as usize,
                            color: tri.color & 0xFF,
                        })
                    } else {
                        Fill::Texture(TextureFill {
                            textures,
                            m0: tri.tex_m0 as usize,
                            m1: tri.tex_m1 as usize,
                            color: tri.color & 0xFF,
                        })
                    }
                }
            } else {
                if tri.color & 0x8000 != 0 {
                    Fill::FlatAlpha(TextureFill {
                        textures,
                        m0: tri.tex_m0 as usize,
                        m1: tri.tex_m1 as usize,
                        color: tri.color & 0xFF,
                    })
                } else {
                    Fill::Flat(TextureFill {
                        textures,
                        m0: tri.tex_m0 as usize,
                        m1: tri.tex_m1 as usize,
                        color: tri.color & 0xFF,
                    })
                }
            };

            let clip_mask = a_clip | b_clip | c_clip;
            metrics.tri_fetch_timer.stop(tri_fetch_start);
            if clip_mask == 0 {
                fb.render_tri_clipped(a, b, c, uv_a, uv_b, uv_c, fill, tri_idx, config, metrics);
            } else {
                fb.render_tri(
                    a, b, c, uv_a, uv_b, uv_c, clip_mask, fill, tri_idx, config, metrics,
                );
            }
            tri_fetch_start = metrics.tri_fetch_timer.start();
        }
    }
    metrics.tri_fetch_timer.stop(tri_fetch_start);
}
