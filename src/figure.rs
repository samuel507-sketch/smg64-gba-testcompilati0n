use super::*;

#[derive(Copy, Clone, Debug)]
#[allow(dead_code)]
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
    use common::figures as f;
    match id {
        FigureModelId::Mario => asset!("mario.data" => f::Mario).as_figure_model(),
        FigureModelId::Goomba => asset!("goomba.data" => f::Goomba).as_figure_model(),
        FigureModelId::Toad => asset!("toad.data" => f::Toad).as_figure_model(),
        FigureModelId::Koopa => asset!("koopa.data" => f::Koopa).as_figure_model(),
        FigureModelId::Larry => asset!("larry.data" => f::Larry).as_figure_model(),
        FigureModelId::Door => asset!("door.data" => f::Door).as_figure_model(),
        FigureModelId::Star => asset!("star.data" => f::Star).as_figure_model(),
        FigureModelId::Yoshi => asset!("yoshi.data" => f::Yoshi).as_figure_model(),
        FigureModelId::Wario => asset!("wario.data" => f::Wario).as_figure_model(),
        FigureModelId::Luigi => asset!("luigi.data" => f::Luigi).as_figure_model(),
        FigureModelId::Coin => asset!("coin.data" => f::Coin).as_figure_model(),
        FigureModelId::BobBridge => asset!("bob_bridge.data" => f::BobBridge).as_figure_model(),
    }
}

#[inline]
pub fn render(
    model_id: FigureModelId,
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

    struct PointBuf {
        entries: [(Vec3<F32>, u8); MAX_POINTS],
    }

    const MAX_POINTS: usize = 192;
    #[link_section = ".ewram"]
    static POINTS: GlobalState<PointBuf> = GlobalState::new(PointBuf {
        entries: [(Vec3::new(F32::zero(), F32::zero(), F32::zero()), 0); MAX_POINTS],
    });
    let points = unsafe { POINTS.get_mut_unchecked() };

    metrics.input_points.count(model.points.len());

    #[cfg(any(debug_assertions, not(feature = "gotta_go_fast")))]
    assert!(
        figure_points.len() < MAX_POINTS,
        "{:?}.points.len > {} ({})",
        model_id,
        MAX_POINTS,
        figure_points.len()
    );

    // Transform
    {
        let transform_start = metrics.transform_timer.start();

        for point_idx in 0..figure_points.len() {
            // Transform vertices to screen space, compute clip code
            let pos = index(&figure_points, point_idx).pos_fixed();
            unsafe {
                transform.transform_with_clip_fast(&pos, index_mut(&mut points.entries, point_idx));
            }
            metrics.points_transformed.count(1);
        }
        metrics.transform_timer.stop(transform_start);
    }

    let mut tri_fetch_start = metrics.tri_fetch_timer.start();
    for billboard in model.billboards {
        in_rom(|| {
            let texture = index(&model.textures, billboard.tex_m0 as usize);
            billboard::draw(
                billboard, &transform, cam_output, texture, None, false, fb, config, metrics,
            );
        });
    }

    for e in axis {
        let tri = unsafe { &model.tris.get_unchecked(e.tri_idx as usize) };

        let (a, a_clip) = *index(&points.entries, tri.a.point as usize);
        let (b, b_clip) = *index(&points.entries, tri.c.point as usize);
        let (c, c_clip) = *index(&points.entries, tri.b.point as usize);

        // If at least one of the clipping planes obscures all of the points, skip the triangle
        if a_clip & b_clip & c_clip != 0 {
            continue;
        }

        let (uv_a, uv_b, uv_c) = (tri.a.uv_fixed(), tri.c.uv_fixed(), tri.b.uv_fixed());

        let (m0, m1) = (
            index(model.textures, tri.tex_m0 as usize),
            index(model.textures, tri.tex_m1 as usize),
        );
        let color = tri.color;
        let fill = if config.figure_textures {
            if tri.color & 0x8000 != 0 {
                if config.double_hres {
                    Fill::TextureAlphaDouble(TextureFill { m0, m1, color })
                } else {
                    Fill::TextureAlpha(TextureFill { m0, m1, color })
                }
            } else {
                if config.double_hres {
                    Fill::TextureDouble(TextureFill { m0, m1, color })
                } else {
                    Fill::Texture(TextureFill { m0, m1, color })
                }
            }
        } else {
            if tri.color & 0x8000 != 0 {
                Fill::FlatAlpha(TextureFill { m0, m1, color })
            } else {
                Fill::Flat(TextureFill { m0, m1, color })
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
    metrics.tri_fetch_timer.stop(tri_fetch_start);
}
