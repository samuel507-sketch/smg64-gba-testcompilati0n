use super::*;

#[inline]
#[link_section = ".text"]
pub fn draw(
    billboard: &Billboard,
    transform: &Transform,
    cam_output: &CameraOutput,
    rescale: Fp,
    textures: Textures,
    fb: Fb,
    config: &Config,
    metrics: &Metrics,
) {
    let fill = Fill::TextureAlpha(TextureFill {
        textures,
        m0: billboard.tex_m0 as usize,
        m1: billboard.tex_m1 as usize,
        color: 0,
    });

    let tsz = Fp::from_i32(32);
    let min = cam_output.view_to_screen
        * billboard
            .bounds_min
            .map(|e| Fp::from_raw(e as i32) * rescale)
            .with_z(Fp::zero());
    let max = cam_output.view_to_screen
        * billboard
            .bounds_max
            .map(|e| Fp::from_raw(e as i32) * rescale)
            .with_z(Fp::zero());
    let pos = transform.transform(billboard.origin.pos_fixed());

    let v00 = (
        pos + Vec2::new(min.x, min.y),
        Vec2::new(Fp::zero(), Fp::zero()),
    );
    let v01 = (pos + Vec2::new(min.x, max.y), Vec2::new(Fp::zero(), tsz));
    let v10 = (pos + Vec2::new(max.x, min.y), Vec2::new(tsz, Fp::zero()));
    let v11 = (pos + Vec2::new(max.x, max.y), Vec2::new(tsz, tsz));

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
