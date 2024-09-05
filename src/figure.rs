use super::*;

#[derive(Copy, Clone)]
pub enum FigureModelId {
    Mario,
    Goomba,
    Toad,
    Koopa,
    Larry,
    Door,
    Star,
    Yoshi,
    Wario,
    Luigi,
    Coin,
}

pub fn load(id: FigureModelId) -> FigureModel<'static> {
    #[repr(align(4))]
    struct Align<T>(T);

    match id {
        FigureModelId::Mario => {
            static DATA: Align<[u8; 86464]> = Align(*include_bytes!("../processed/mario.data"));
            bytemuck::from_bytes::<common::figures::Mario>(&DATA.0[..]).as_figure_model()
        }
        FigureModelId::Goomba => {
            static DATA: Align<[u8; 11580]> = Align(*include_bytes!("../processed/goomba.data"));
            bytemuck::from_bytes::<common::figures::Goomba>(&DATA.0[..]).as_figure_model()
        }
        FigureModelId::Toad => {
            static DATA: Align<[u8; 22168]> = Align(*include_bytes!("../processed/toad.data"));
            bytemuck::from_bytes::<common::figures::Toad>(&DATA.0[..]).as_figure_model()
        }
        FigureModelId::Koopa => {
            static DATA: Align<[u8; 33044]> = Align(*include_bytes!("../processed/koopa.data"));
            bytemuck::from_bytes::<common::figures::Koopa>(&DATA.0[..]).as_figure_model()
        }
        FigureModelId::Larry => {
            static DATA: Align<[u8; 45532]> = Align(*include_bytes!("../processed/larry.data"));
            bytemuck::from_bytes::<common::figures::Larry>(&DATA.0[..]).as_figure_model()
        }
        FigureModelId::Door => {
            static DATA: Align<[u8; 13268]> = Align(*include_bytes!("../processed/door.data"));
            bytemuck::from_bytes::<common::figures::Door>(&DATA.0[..]).as_figure_model()
        }
        FigureModelId::Star => {
            static DATA: Align<[u8; 5168]> = Align(*include_bytes!("../processed/star.data"));
            bytemuck::from_bytes::<common::figures::Star>(&DATA.0[..]).as_figure_model()
        }
        FigureModelId::Yoshi => {
            static DATA: Align<[u8; 47108]> = Align(*include_bytes!("../processed/yoshi.data"));
            bytemuck::from_bytes::<common::figures::Yoshi>(&DATA.0[..]).as_figure_model()
        }
        FigureModelId::Wario => {
            static DATA: Align<[u8; 88196]> = Align(*include_bytes!("../processed/wario.data"));
            bytemuck::from_bytes::<common::figures::Wario>(&DATA.0[..]).as_figure_model()
        }
        FigureModelId::Luigi => {
            static DATA: Align<[u8; 92036]> = Align(*include_bytes!("../processed/luigi.data"));
            bytemuck::from_bytes::<common::figures::Luigi>(&DATA.0[..]).as_figure_model()
        }
        FigureModelId::Coin => {
            static DATA: Align<[u8; 2096]> = Align(*include_bytes!("../processed/coin.data"));
            bytemuck::from_bytes::<common::figures::Coin>(&DATA.0[..]).as_figure_model()
        }
    }
}

#[inline]
pub fn render(
    model: &FigureModel<'static>,
    figure_points: &[ModelPoint],
    figure_transform: &Transform,
    rescale: F32,
    cam_output: &CameraOutput,
    fb: Fb,
    config: &Config,
    metrics: &Metrics,
) {
    let (axis, _) = util::closest_axis_figure(&model.axes, cam_output, &figure_transform);

    let transform = figure_transform
        .with_scale(Vec3::broadcast(rescale))
        .apply(&cam_output.to_screen);

    let textures = Textures::new(&model.textures);

    struct PointBuf {
        entries: [(Vec3<F32>, u8); MAX_POINTS],
    }

    const MAX_POINTS: usize = 128;
    #[link_section = ".ewram"]
    static POINTS: GlobalState<PointBuf> = GlobalState::new(PointBuf {
        entries: [(Vec3::new(F32::zero(), F32::zero(), F32::zero()), 0); MAX_POINTS],
    });
    let points = unsafe { POINTS.get_mut_unchecked() };

    metrics.input_points.count(model.points.len());

    #[cfg(any(debug_assetions, not(feature = "gotta_go_fast")))]
    assert!(figure_points.len() < MAX_POINTS, "{}", model.points.len());

    // Transform
    {
        let transform_start = metrics.transform_timer.start();

        in_iwram(|| {
            for point_idx in 0..figure_points.len() {
                // Transform vertices to screen space, compute clip code
                let pos = index(&figure_points, point_idx).pos_fixed().map(from_fp);
                unsafe {
                    transform.transform_with_clip_fast(
                        &pos,
                        points.entries.get_unchecked_mut(point_idx),
                    );
                }
                metrics.points_transformed.count(1);
            }
        });
        metrics.transform_timer.stop(transform_start);
    }

    let mut tri_fetch_start = metrics.tri_fetch_timer.start();
    for billboard in model.billboards {
        in_rom(|| {
            billboard::draw(
                billboard, &transform, cam_output, rescale, textures, None, false, fb, config,
                metrics,
            );
        });
    }

    in_iwram(|| {
        for e in axis {
            let tri = unsafe { &model.tris.get_unchecked(e.tri_idx as usize) };

            let (a, a_clip) = *index(&points.entries, tri.a.point as usize);
            let (b, b_clip) = *index(&points.entries, tri.c.point as usize);
            let (c, c_clip) = *index(&points.entries, tri.b.point as usize);

            // If at least one of the clipping planes obscures all of the points, skip the triangle
            if a_clip & b_clip & c_clip != 0 {
                continue;
            }

            let (uv_a, uv_b, uv_c) = (
                tri.a.uv_fixed().map(from_fp),
                tri.c.uv_fixed().map(from_fp),
                tri.b.uv_fixed().map(from_fp),
            );

            let fill = if config.figure_textures {
                if tri.color & 0x8000 != 0 {
                    if config.double_hres {
                        Fill::TextureAlphaDouble(TextureFill {
                            textures,
                            m0: tri.tex_m0 as usize,
                            m1: tri.tex_m1 as usize,
                            color: tri.color,
                        })
                    } else {
                        Fill::TextureAlpha(TextureFill {
                            textures,
                            m0: tri.tex_m0 as usize,
                            m1: tri.tex_m1 as usize,
                            color: tri.color,
                        })
                    }
                } else {
                    if config.double_hres {
                        Fill::TextureDouble(TextureFill {
                            textures,
                            m0: tri.tex_m0 as usize,
                            m1: tri.tex_m1 as usize,
                            color: tri.color,
                        })
                    } else {
                        Fill::Texture(TextureFill {
                            textures,
                            m0: tri.tex_m0 as usize,
                            m1: tri.tex_m1 as usize,
                            color: tri.color,
                        })
                    }
                }
            } else {
                if tri.color & 0x8000 != 0 {
                    Fill::FlatAlpha(TextureFill {
                        textures,
                        m0: tri.tex_m0 as usize,
                        m1: tri.tex_m1 as usize,
                        color: tri.color,
                    })
                } else {
                    Fill::Flat(TextureFill {
                        textures,
                        m0: tri.tex_m0 as usize,
                        m1: tri.tex_m1 as usize,
                        color: tri.color,
                    })
                }
            };

            let prng = e.tri_idx;

            let clip_mask = a_clip | b_clip | c_clip;
            metrics.tri_fetch_timer.stop(tri_fetch_start);
            if clip_mask == 0 {
                fb.render_tri_clipped(a, b, c, uv_a, uv_b, uv_c, fill, prng, config, metrics);
            } else {
                fb.render_tri(
                    a, b, c, uv_a, uv_b, uv_c, clip_mask, fill, prng, config, metrics,
                );
            }
            tri_fetch_start = metrics.tri_fetch_timer.start();
        }
    });
    metrics.tri_fetch_timer.stop(tri_fetch_start);
}
