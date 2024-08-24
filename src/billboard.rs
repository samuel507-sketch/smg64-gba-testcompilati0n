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

    let tsz: Fp = Fp::from_i32(32);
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

    // Near plane
    if pos.z < Fp::one() {
        return;
    }

    let v00 = Fb::project_point(pos + max, config);
    let v11 = Fb::project_point(pos + min, config);

    if (v11 - v00).map(|e| e <= 0).reduce_or() {
        return;
    }

    let delta: Vec2<Fp> = Vec2::broadcast(tsz).map2(v11 - v00, |e, d| e / d);

    let min: Vec2<i32> = Vec2::max(v00, Vec2::zero());
    let max: Vec2<i32> = Vec2::min(v11, Vec2::new(Fb::W as i32, config.screen_height as i32));

    let texels = unsafe { textures.get_entry(billboard.tex_m0 as usize) };

    in_iwram(|| {
        let mut ty = tsz - delta.y * Fp::from_i32((min - v00).y);
        for y in min.y..max.y {
            ty -= delta.y;
            let mut tx = delta.x * Fp::from_i32((min - v00).x);
            for x in min.x..max.x {
                unsafe {
                    let texel = texels
                        .add((ty.int() * tsz.int() + tx.int()) as usize)
                        .read();
                    if texel != 0 {
                        fb.ptr_at(x as usize, y as usize).cast::<u8>().write(texel);
                    }
                }
                tx += delta.x;
            }
        }
    })
}
