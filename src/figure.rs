use super::*;

#[derive(Copy, Clone)]
pub enum FigureId {
    Mario,
}

pub fn load(id: FigureId) -> Figure<'static> {
    #[repr(align(4))]
    struct Align<T>(T);

    match id {
        FigureId::Mario => {
            static DATA: Align<[u8; 117180]> = Align(*include_bytes!("../processed/mario.data"));
            bytemuck::from_bytes::<common::figures::Mario>(&DATA.0[..]).as_figure()
        }
    }
}

#[link_section = ".fast_text"]
#[inline(never)]
pub fn render(
    figure: &Figure<'static>,
    points: &[Vec3<Fp>],
    figure_transform: &Transform,
    cam_output: &CameraOutput,
    fb: Fb,
    metrics: &Metrics,
) {
    let (axis, _) = util::closest_axis_figure(&figure.axes, cam_output, &figure_transform);

    let transform = figure_transform.apply(&cam_output.to_screen);

    let tex_cache = TextureCache::new(&figure.textures, [None; 4]);

    for e in axis {
        let tri = unsafe { &figure.tris.get_unchecked(e.tri_idx as usize) };

        let transform = |v: ModelVert| {
            let mpos = *index(points, v.point as usize)
                // TODO: Don't hard-code scale
                * Vec3::new(Fp::from_f32(0.075), Fp::from_f32(0.075), Fp::from_f32(0.07));
            metrics.points_transformed.count(1);
            transform.transform_with_clip(mpos)
        };

        let ((a, a_clip), (b, b_clip), (c, c_clip)) =
            (transform(tri.a), transform(tri.c), transform(tri.b));

        let (uv_a, uv_b, uv_c) = (tri.a.uv_fixed(), tri.c.uv_fixed(), tri.b.uv_fixed());

        let draw_start = black_box(TIMER2_COUNT.read());

        const TEXTURE_MAPPING: bool = true;
        let fill = if TEXTURE_MAPPING {
            if tri.color & 0x8000 != 0 {
                Fill::TextureAlpha(TextureFill {
                    cache: &tex_cache,
                    m0: tri.tex_m0 as usize,
                    m1: tri.tex_m1 as usize,
                })
            } else {
                Fill::Texture(TextureFill {
                    cache: &tex_cache,
                    m0: tri.tex_m0 as usize,
                    m1: tri.tex_m1 as usize,
                })
            }
        } else {
            Fill::Flat(FlatFill(tri.color))
        };

        let clip_mask = a_clip | b_clip | c_clip;
        if clip_mask == 0 {
            fb.render_tri_clipped(
                a,
                b,
                c,
                uv_a,
                uv_b,
                uv_c,
                fill,
                e.tri_idx.wrapping_mul(137) as u16,
                metrics,
            );
        } else {
            fb.render_tri(
                a,
                b,
                c,
                uv_a,
                uv_b,
                uv_c,
                clip_mask,
                fill,
                e.tri_idx.wrapping_mul(137) as u16,
                metrics,
            );
        }
    }
}
