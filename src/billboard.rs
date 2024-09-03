use super::*;

#[inline]
pub fn draw(
    billboard: &Billboard,
    transform: &Transform,
    cam_output: &CameraOutput,
    rescale: Fp,
    textures: Textures,
    remap_lut: Option<&[u8; 256]>,
    is_angled: bool,
    fb: Fb,
    config: &Config,
    metrics: &Metrics,
) {
    let tsz: Fp = Fp::from_i32(32);
    let pos = transform.transform(billboard.origin.pos_fixed());

    let scale = if is_angled {
        // TODO: Make this fast!
        let pos_view = cam_output.to_view.transform(billboard.origin.pos_fixed());
        let angle = Fp::from_f32(Float::atan2(pos_view.y.to_f32(), pos_view.z.to_f32()))
            + billboard.angle
            + cam_output.camera.ori.y;
        let scale_y = Fp::from_f32(Float::cos(angle.to_f32()));
        Vec2::new(Fp::one(), scale_y)
    } else {
        Vec2::one()
    };

    let min = cam_output.view_to_screen
        * (billboard
            .bounds_min
            .map(|e| Fp::from_raw(e as i32) * rescale)
            * scale)
            .with_z(Fp::zero());
    let max = cam_output.view_to_screen
        * (billboard
            .bounds_max
            .map(|e| Fp::from_raw(e as i32) * rescale)
            * scale)
            .with_z(Fp::zero());

    // Near plane
    if pos.z < Fp::one() {
        return;
    }

    // Sub-pixel correction
    let v00 = Fb::project_point(pos + max, config) - Fp::from_f32(0.5);
    let v11 = Fb::project_point(pos + min, config) - Fp::from_f32(0.5);

    // Don't draw the billboard if it is not well-formed
    if !(v11 - v00)
        .map(|e| (1..1024).contains(&e.int()))
        .reduce_and()
    {
        return;
    }

    let delta = Vec2::broadcast(tsz).map2(v11 - v00, |e, d| {
        e * unsafe { recip::<64, 1024>(d.int()) } / 64
    });

    use vek::num_traits::Float;
    let min = Vec2::max(v00, Vec2::zero()).map(|e: Fp| e.ceil());
    let max = Vec2::min(
        v11,
        Vec2::new(Fb::W as i32, config.screen_height as i32).map(Fp::from_i32),
    )
    .map(|e: Fp| e.floor());
    let sz = max - min;

    // TODO: Too much magic here
    in_iwram(|| unsafe {
        let texels = textures.get_entry(billboard.tex_m0 as usize);

        #[inline]
        unsafe fn draw_billboard(
            delta: Vec2<Fp>,
            min: Vec2<Fp>,
            max: Vec2<Fp>,
            sz: Vec2<Fp>,
            v00: Vec2<Fp>,
            v11: Vec2<Fp>,
            tsz: Fp,
            fb: Fb,
            texels: *const u8,
            shader: impl Fn(u8, u8) -> u8,
        ) {
            let tx = delta.x * (min - v00).x;
            let mut ty = tsz - delta.y * (min - v00).y;

            let mut px_ptr = fb.ptr_at(min.x.int() as usize, min.y.int() as usize);
            let area_end = px_ptr.add(Fb::W * sz.y.int() as usize);
            while px_ptr < area_end {
                {
                    let mut tx = tx;
                    let mut px_ptr = px_ptr;
                    let tx_ptr = texels.add((ty.int() * tsz.int()) as usize);
                    let row_end = px_ptr.add(sz.x.int() as usize);
                    while px_ptr < row_end {
                        let texel = util::load_offset(tx_ptr, tx.int() as u32) as u8;
                        if texel != 0 {
                            let old_px = px_ptr.cast::<u8>().read();
                            px_ptr.cast::<u8>().write(shader(texel, old_px));
                        }

                        px_ptr = px_ptr.add(1);
                        tx += delta.x;
                    }
                }
                ty -= delta.y;
                px_ptr = px_ptr.add(Fb::W);
            }
        }

        if let Some(remap_lut) = remap_lut {
            draw_billboard(
                delta,
                min,
                max,
                sz,
                v00,
                v11,
                tsz,
                fb,
                texels,
                |texel, old_px| remap_lut[old_px as usize],
            );
        } else {
            draw_billboard(
                delta,
                min,
                max,
                sz,
                v00,
                v11,
                tsz,
                fb,
                texels,
                |texel, old_px| texel,
            );
        }
    })
}
