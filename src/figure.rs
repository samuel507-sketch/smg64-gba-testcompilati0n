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
    BobBridge,
}

pub fn load(id: FigureModelId) -> FigureModel<'static> {
    #[repr(align(4))]
    struct Align<T>(T);

    match id {
        FigureModelId::Mario => {
            asset!("../processed/mario.data" => common::figures::Mario).as_figure_model()
        }
        FigureModelId::Goomba => {
            asset!("../processed/goomba.data" => common::figures::Goomba).as_figure_model()
        }
        FigureModelId::Toad => {
            asset!("../processed/toad.data" => common::figures::Toad).as_figure_model()
        }
        FigureModelId::Koopa => {
            asset!("../processed/koopa.data" => common::figures::Koopa).as_figure_model()
        }
        FigureModelId::Larry => {
            asset!("../processed/larry.data" => common::figures::Larry).as_figure_model()
        }
        FigureModelId::Door => {
            asset!("../processed/door.data" => common::figures::Door).as_figure_model()
        }
        FigureModelId::Star => {
            asset!("../processed/star.data" => common::figures::Star).as_figure_model()
        }
        FigureModelId::Yoshi => {
            asset!("../processed/yoshi.data" => common::figures::Yoshi).as_figure_model()
        }
        FigureModelId::Wario => {
            asset!("../processed/wario.data" => common::figures::Wario).as_figure_model()
        }
        FigureModelId::Luigi => {
            asset!("../processed/luigi.data" => common::figures::Luigi).as_figure_model()
        }
        FigureModelId::Coin => {
            asset!("../processed/coin.data" => common::figures::Coin).as_figure_model()
        }
        FigureModelId::BobBridge => {
            asset!("../processed/bob_bridge.data" => common::figures::BobBridge).as_figure_model()
        }
    }
}

#[inline]
pub fn render(
    model: &FigureModel<'static>,
    figure_points: &[ModelPoint],
    figure_transform: &Transform,
    cam_output: &CameraOutput,
    fb: Fb,
    config: &Config,
    metrics: &Metrics,
) {
    let (axis, _) = util::closest_axis_figure(&model.axes, cam_output, &figure_transform);

    let transform = figure_transform.apply(&cam_output.to_screen);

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
                billboard, &transform, cam_output, textures, None, false, fb, config, metrics,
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
