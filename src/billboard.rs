//! Code for rendering billboards (flat camera-facing textures like trees, coins, etc.).

use super::*;

// #[inline(never)]
// #[cfg_attr(platform = "gba", link_section = ".fast_text")]
// #[cfg_attr(platform = "gba", instruction_set(arm::a32))]
#[inline(always)]
pub fn draw<E: Env>(
    billboard: &Billboard,
    transform: &Transform,
    cam_output: &CameraOutput,
    texture: &Texture,
    remap_lut: Option<&[u8; 256]>,
    is_angled: bool,
    fb: Fb<E>,
    config: &Config,
    metrics: &Metrics,
) {
    let tsz = F32::from_int(32);

    // Find the position of the billboard in screen space
    let pos = transform.transform(billboard.origin.pos_fixed());
    if pos.z < F32::zero() {
        // Cull if behind camera
        return;
    }

    // Calculate the size of the billboard based on the camera angle
    let scale = if is_angled {
        let angle = billboard.angle + cam_output.camera.ori.y - pos.y.atan2_fast(pos.z);
        Vec2::new(F32::one(), angle.cos())
    } else {
        Vec2::one()
    };

    // Get the minimum and maximum screen coordinates that the billboard will be displayed at
    // TODO: This can be optimised to avoid the extra transform
    // TODO: Use `F16` rather than `i16` in `Billboard`
    let min = cam_output.view_to_screen
        * (billboard.bounds_min.map(F16::cast) * scale).with_z(F32::zero());
    let max = cam_output.view_to_screen
        * (billboard.bounds_max.map(F16::cast) * scale).with_z(F32::zero());

    // Sub-pixel correction
    let v00 = fb.project_point(pos + max, config);
    let v11 = fb.project_point(pos + min, config);

    // Don't draw the billboard if it is not well-formed
    if (v11 - v00).reduce_min() < F32::one() {
        return;
    }

    // Get the x/y scale of the billboard in screen coordinates (i.e: how many texels get skipped for each screen pixel)
    let delta = Vec2::broadcast(tsz).map2(v11 - v00, |e, diff| {
        let d: F<i32, 12>;
        #[cfg(platform = "gba")]
        {
            d = (e * diff.shr(6).recip_prec::<12, 10>()).conv().shr(6);
        }
        #[cfg(not(platform = "gba"))]
        {
            // More precision on non-GBA platforms is nice
            d = F::<i32, 12>::from_f32(e.to_f32() / diff.to_f32());
        }
        d
    });

    // A little bit of clamping, to avoid drawing things off-screen
    let min = Vec2::max(v00, Vec2::zero()).map(|e: F32| e.ceil());
    let max = Vec2::min(
        v11,
        Vec2::new(Fb::<E>::W as i32, config.screen_height as i32).map(F32::from_int),
    )
    .map(|e: F32| e.floor());
    let sz = max - min;

    // Select mipmap based on the billboard scale
    let texels = if sz.x > tsz.shr(1) {
        texture.texels[0].as_ptr()
    } else {
        texture.texels[1].as_ptr()
    };

    // TODO: Too much magic here
    #[inline(always)]
    unsafe fn draw_billboard<E: Env>(
        delta: Vec2<F<i32, 12>>,
        min: Vec2<F32>,
        sz: Vec2<F32>,
        v00: Vec2<F32>,
        tsz: F32,
        fb: Fb<E>,
        texels: *const u8,
        shader: impl Fn(u8, u8) -> u8,
    ) {
        let tx = delta.x * (min - v00).x;
        let mut ty = (tsz.conv() - delta.y * (min - v00).y).min((tsz - F32::one()).conv());

        let mut px_ptr = fb.ptr_at(min.x.int() as usize, min.y.int() as usize);
        let area_end = px_ptr.add(Fb::<E>::W * sz.y.round().int() as usize);

        // Draw each billboard row
        while px_ptr < area_end {
            {
                let mut tx = tx;
                let mut px_ptr = px_ptr;
                let tx_ptr = texels.add((ty.int() * tsz.int()) as usize);
                let row_end = px_ptr.add(sz.x.int() as usize);
                // Draw each billboard texel
                while px_ptr < row_end {
                    // let texel = util::load_offset(tx_ptr, tx.int() as u32) as u8;
                    let texel = tx_ptr.add(tx.int() as usize).read();
                    // Don't draw transparent texels
                    if texel != 0 {
                        let old_px = px_ptr.cast::<u8>().read();
                        draw::write_px(px_ptr, shader(texel, old_px));
                    }

                    px_ptr = px_ptr.add(1);
                    tx += delta.x;
                }
            }
            ty = (ty - delta.y).max(F::<i32, 12>::zero());
            px_ptr = px_ptr.add(Fb::<E>::W);
        }
    }

    let raster_start = metrics.raster_timer.start();
    unsafe {
        // The `draw_billboard` function is generic over a 'mapping' function, which combines the texel and background pixels.
        // This allows us to implement translucent solid-colour billboards that remap background pixels using a lookup table
        // (LUT). This logic selects which drawing approach to use.
        if let Some(remap_lut) = remap_lut {
            draw_billboard(delta, min, sz, v00, tsz, fb, texels, |_, old_px| {
                remap_lut[old_px as usize]
            });
        } else {
            draw_billboard(delta, min, sz, v00, tsz, fb, texels, |texel, _| texel);
        }
    }
    metrics.raster_timer.stop(raster_start);
}
