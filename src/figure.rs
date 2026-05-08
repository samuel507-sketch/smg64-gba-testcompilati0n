//! Code for drawing figures.
//!
//! Figures are entities that have a drawable component in the world like the player, enemies, moving platforms, items, etc.

use super::*;

/// Load the given figure model from the ROM based on its ID.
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
        FigureModelId::Sign => asset!("sign.data" => f::Sign).as_figure_model(),
        FigureModelId::Tree => asset!("tree.data" => f::Tree).as_figure_model(),
    }
}

/// Render the given figure model with the given vertices ('figure points'), transformation, and other attributes.
///
/// Sometimes, figures (such as doors) are mirrored. Normally, this results in triangles being inverted. `flip_tris` can be
/// passed to indicate that triangles should be flipped to negate this problem.
#[inline(never)]
#[cfg_attr(platform = "gba", unsafe(link_section = ".fast_text"))]
#[cfg_attr(platform = "gba", instruction_set(arm::a32))]
pub fn render<E: Env>(
    model: &FigureModel<'static>,
    figure_points: &[ModelPoint],
    figure_transform: &Transform,
    flip_tris: bool,
    cam_output: &CameraOutput,
    fb: Fb<E>,
    config: &Config,
    metrics: &Metrics,
) {
    // Figure rendering doesn't use triangle sorting, in the name of speed. However, if we were to just draw triangles in any
    // old other we'd get some pretty weird draw order problems. To get around this, we pre-compute (at build time) a sorted list
    // of each figure's triangles from each of the cardinal axes (i.e: north, east, south, west). This code is deciding which of
    // these cardinal axes is closest to the camera's current direction, which determines the order in which we'll draw the
    // figure triangles.
    let (axis, _) = util::closest_axis_figure(&model.axes, cam_output, &figure_transform);

    // The figure's transform is in world space, but we need to transform vertices to view space. Here, we apply the camera
    // transform on top of the world space transform, giving us a transform that goes from figure space immediately to view space
    let transform = figure_transform.apply(&cam_output.to_screen);

    const MAX_POINTS: usize = 192;
    /// A buffer of memory used to store figure vertices (points)
    struct PointBuf {
        /// Each entry is a position and a clip mask
        entries: [(Vec3<F32>, u8); MAX_POINTS],
    }
    #[unsafe(link_section = ".ewram")]
    static POINTS: GlobalState<PointBuf> = GlobalState::new(PointBuf {
        entries: [(Vec3::new(F32::zero(), F32::zero(), F32::zero()), 0); MAX_POINTS],
    });
    let points = unsafe { POINTS.get_mut_unchecked() };

    metrics.input_points.count(model.points.len());

    // Make sure there's actually enough space in the buffer for the figure's vertices
    #[cfg(any(debug_assertions, not(feature = "gotta_go_fast")))]
    assert!(
        figure_points.len() < MAX_POINTS,
        "figure_points.len > {} ({})",
        MAX_POINTS,
        figure_points.len()
    );

    // Transform figure vertices to view space, placing them into the buffer
    {
        let transform_start = metrics.transform_timer.start();

        for point_idx in 0..figure_points.len() {
            // Transform vertices to view space, compute clip code
            let pos = index(&figure_points, point_idx).pos_fixed();
            unsafe {
                transform.transform_with_clip_fast(&pos, index_mut(&mut points.entries, point_idx));
            }
            metrics.points_transformed.count(1);
        }
        metrics.transform_timer.stop(transform_start);
    }

    // Figures can also include billboards as part of their model. For example, goomba 'stems' (?!) are actually a circle
    // billboard. Really we should draw these interspersed with normal triangles, but for now we just draw billboards first.
    for billboard in model.billboards {
        in_rom(|| {
            let texture = index(&model.textures, billboard.tex_id as usize);
            billboard::draw(
                billboard, &transform, cam_output, texture, None, false, fb, config, metrics,
            );
        });
    }

    // Iterate through all of the figure's triangles, in the order specified by the sorted axis list (see above), rendering them.
    let mut tri_fetch_start = metrics.tri_fetch_timer.start();
    for e in axis {
        let tri = unsafe { &model.tris.get_unchecked(e.tri_idx as usize) };

        // Fetch the triangle vertices from the point buffer. This is also where we apply triangle flipping.
        let (a, a_clip) = *index(&points.entries, tri.a.point as usize);
        let (b, b_clip) = *index(
            &points.entries,
            if flip_tris { tri.b.point } else { tri.c.point } as usize,
        );
        let (c, c_clip) = *index(
            &points.entries,
            if flip_tris { tri.c.point } else { tri.b.point } as usize,
        );

        // If at least one of the clipping planes obscures all of the points, skip the triangle
        if a_clip & b_clip & c_clip != 0 {
            continue;
        }

        // Fetch the triangle UVs
        let (uv_a, uv_b, uv_c) = if flip_tris {
            (tri.a.uv_fixed(), tri.b.uv_fixed(), tri.c.uv_fixed())
        } else {
            (tri.a.uv_fixed(), tri.c.uv_fixed(), tri.b.uv_fixed())
        };

        let fill = FillData {
            color: tri.color,
            tex: index(model.textures, tri.tex_id as usize),
        };

        let prng = e.tri_idx;

        let clip_mask = a_clip | b_clip | c_clip;
        metrics.tri_fetch_timer.stop(tri_fetch_start);

        // Draw the triangle
        fb.render_tri(
            a, b, c, uv_a, uv_b, uv_c, clip_mask, fill, prng, config, metrics,
        );

        tri_fetch_start = metrics.tri_fetch_timer.start();
    }
    metrics.tri_fetch_timer.stop(tri_fetch_start);
}
