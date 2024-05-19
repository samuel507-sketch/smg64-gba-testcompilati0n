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
            static DATA: Align<[u8; 7520]> = Align(*include_bytes!("../processed/mario.data"));
            bytemuck::from_bytes::<common::figures::Mario>(&DATA.0[..]).as_figure()
        }
    }
}

#[link_section = ".iwram"]
#[inline(never)]
pub fn render(
    figure: &Figure<'static>,
    wpos: Vec3<Fp>,
    cam_output: &CameraOutput,
    fb: Fb,
    metrics: &Metrics,
) {
    let (axis, _, axis_test) = util::closest_axis(&figure.axes, cam_output);

    let tex_cache = TextureCache::new(&figure.textures, [None; 4]);

    for e in axis {
        let tri = unsafe { &figure.tris.get_unchecked(e.tri_idx as usize) };

        let transform = |v: ModelVert| {
            let mpos = index(&figure.points, v.point as usize).pos_fixed() * Fp::from_f32(0.07);
            metrics.points_transformed.count(1);
            cam_output.to_screen.transform(mpos + wpos)
        };

        // TODO: Why are we flipping winding order? Is the asset wrong?
        let (a, b, c) = (transform(tri.a), transform(tri.c), transform(tri.b));

        let (uv_a, uv_b, uv_c) = (tri.a.uv_fixed(), tri.b.uv_fixed(), tri.c.uv_fixed());

        let draw_start = black_box(TIMER2_COUNT.read());

        let fill = if tri.color & 0x8000 != 0 {
            Fill::Texture(TextureFill {
                cache: &tex_cache,
                m0: tri.tex_m0 as usize,
                m1: tri.tex_m1 as usize,
            })
        } else {
            Fill::Flat(FlatFill(tri.color))
        };

        let clip_start = metrics.clip_timer.start();
        fb.render_tri(a, b, c, uv_a, uv_b, uv_c, fill, Color::RED.0, metrics);
        metrics.clip_timer.stop(clip_start);
    }
}
