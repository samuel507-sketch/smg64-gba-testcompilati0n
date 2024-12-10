use super::*;

// #[inline(never)]
// #[link_section = ".fast_text"]
// #[instruction_set(arm::a32)]
#[inline(always)]
pub fn draw(
    billboard: &Billboard,
    transform: &Transform,
    cam_output: &CameraOutput,
    texture: &Texture,
    remap_lut: Option<&[u8; 256]>,
    is_angled: bool,
    fb: Fb,
    config: &Config,
    metrics: &Metrics,
) {
    let tsz = F32::from_int(32);
    let pos = transform.transform(billboard.origin.pos_fixed());
    if pos.z < F32::zero() {
        // Cull if behind camera
        return;
    }

    let scale = if is_angled {
        // let pos_view = cam_output.to_view.transform(billboard.origin.pos_fixed());
        let angle = /*pos_view.z.atan2_fast(pos_view.y)*/ -billboard.angle - cam_output.camera.ori.y;
        Vec2::new(F32::one(), angle.cos())
    } else {
        Vec2::one()
    };

    // TODO: This can be optimised to avoid the extra transform
    let min = cam_output.view_to_screen
        * (billboard.bounds_min.map(|e| F32::from_raw(e as i32)) * scale).with_z(F32::zero());
    let max = cam_output.view_to_screen
        * (billboard.bounds_max.map(|e| F32::from_raw(e as i32)) * scale).with_z(F32::zero());

    // Sub-pixel correction
    let v00 = fb.project_point(pos + max, config);
    let v11 = fb.project_point(pos + min, config);

    // Don't draw the billboard if it is not well-formed
    if !(v11 - v00)
        .map(|e| (1..1024).contains(&e.int()))
        .reduce_and()
    {
        return;
    }

    let delta = Vec2::broadcast(tsz).map2(v11 - v00, |e, d| {
        (e * d.shr(6).recip_prec::<12, 10>()).shr(6)
    });

    let min = Vec2::max(v00, Vec2::zero()).map(|e: F32| e.ceil());
    let max = Vec2::min(
        v11,
        Vec2::new(Fb::W as i32, config.screen_height as i32).map(F32::from_int),
    )
    .map(|e: F32| e.floor());
    let sz = max - min;

    // Select mipmap
    let texels = if sz.x > tsz.shr(1) {
        texture.texels[0].as_ptr()
    } else {
        texture.texels[1].as_ptr()
    };

    // TODO: Too much magic here
    #[inline(always)]
    unsafe fn draw_billboard(
        delta: Vec2<F32>,
        min: Vec2<F32>,
        sz: Vec2<F32>,
        v00: Vec2<F32>,
        tsz: F32,
        fb: Fb,
        texels: *const u8,
        shader: impl Fn(u8, u8) -> u8,
    ) {
        let tx = delta.x * (min - v00).x;
        let mut ty = tsz - delta.y * (min - v00).y;

        let mut px_ptr = fb.ptr_at(min.x.int() as usize, min.y.int() as usize);
        let area_end = px_ptr.add(Fb::W * sz.y.round().int() as usize);

        while px_ptr < area_end {
            {
                let mut tx = tx;
                let mut px_ptr = px_ptr;
                let tx_ptr = texels.add((ty.int() * tsz.int()) as usize);
                let row_end = px_ptr.add(sz.x.int() as usize);
                while px_ptr < row_end {
                    // let texel = util::load_offset(tx_ptr, tx.int() as u32) as u8;
                    let texel = tx_ptr.add(tx.int() as usize).read();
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

    let raster_start = metrics.raster_timer.start();
    unsafe {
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
