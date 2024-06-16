use super::*;

#[derive(Copy, Clone)]
pub enum FigureId {
    Mario,
    Goomba,
    Toad,
    Koopa,
}

pub fn load(id: FigureId) -> Figure<'static> {
    #[repr(align(4))]
    struct Align<T>(T);

    match id {
        FigureId::Mario => {
            static DATA: Align<[u8; 53964]> = Align(*include_bytes!("../processed/mario.data"));
            bytemuck::from_bytes::<common::figures::Mario>(&DATA.0[..]).as_figure()
        }
        FigureId::Goomba => {
            static DATA: Align<[u8; 9796]> = Align(*include_bytes!("../processed/goomba.data"));
            bytemuck::from_bytes::<common::figures::Goomba>(&DATA.0[..]).as_figure()
        }
        FigureId::Toad => {
            static DATA: Align<[u8; 27352]> = Align(*include_bytes!("../processed/toad.data"));
            bytemuck::from_bytes::<common::figures::Toad>(&DATA.0[..]).as_figure()
        }
        FigureId::Koopa => {
            static DATA: Align<[u8; 38420]> = Align(*include_bytes!("../processed/koopa.data"));
            bytemuck::from_bytes::<common::figures::Koopa>(&DATA.0[..]).as_figure()
        }
    }
}

#[link_section = ".fast_text"]
#[inline(never)]
pub fn render(
    figure: &Figure<'static>,
    get_point: impl Fn(usize) -> Vec3<Fp>,
    figure_transform: &Transform,
    cam_output: &CameraOutput,
    fb: Fb,
    config: &Config,
    metrics: &Metrics,
) {
    let (axis, _) = util::closest_axis_figure(&figure.axes, cam_output, &figure_transform);

    let transform = figure_transform.apply(&cam_output.to_screen);

    let textures = Textures::new(&figure.textures);

    for e in axis {
        let tri = unsafe { &figure.tris.get_unchecked(e.tri_idx as usize) };

        let transform = |v: ModelVert| {
            let mpos = get_point(v.point as usize)
                // TODO: Don't hard-code scale
                * Vec3::new(Fp::from_f32(0.075), Fp::from_f32(0.075), Fp::from_f32(0.07));
            metrics.points_transformed.count(1);
            transform.transform_with_clip(mpos)
        };

        let ((a, a_clip), (b, b_clip), (c, c_clip)) =
            (transform(tri.a), transform(tri.c), transform(tri.b));

        let (uv_a, uv_b, uv_c) = (tri.a.uv_fixed(), tri.c.uv_fixed(), tri.b.uv_fixed());

        let fill = if config.figure_textures {
            if tri.color & 0x8000 != 0 {
                if config.double_hres {
                    Fill::TextureAlphaDouble(TextureFill {
                        textures,
                        m0: tri.tex_m0 as usize,
                        m1: tri.tex_m1 as usize,
                    })
                } else {
                    Fill::TextureAlpha(TextureFill {
                        textures,
                        m0: tri.tex_m0 as usize,
                        m1: tri.tex_m1 as usize,
                    })
                }
            } else {
                if config.double_hres {
                    Fill::TextureDouble(TextureFill {
                        textures,
                        m0: tri.tex_m0 as usize,
                        m1: tri.tex_m1 as usize,
                    })
                } else {
                    Fill::Texture(TextureFill {
                        textures,
                        m0: tri.tex_m0 as usize,
                        m1: tri.tex_m1 as usize,
                    })
                }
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
                config,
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
                config,
                metrics,
            );
        }
    }
}
