//! Various bits of utility code used throughout the codebase.

use super::*;

#[cfg(any(feature = "counters", feature = "timers"))]
use core::cell::Cell;

/// Uses to count the occurrences of various events for the purpose of profiling and metrics.
#[cfg(feature = "counters")]
#[derive(Default)]
pub struct Counter(Cell<usize>);

#[cfg(not(feature = "counters"))]
#[derive(Default)]
pub struct Counter(());

impl Counter {
    #[cfg(feature = "counters")]
    #[inline(always)]
    pub fn reset(&self) {
        self.0.set(0);
    }

    #[cfg(not(feature = "counters"))]
    #[inline(always)]
    pub fn reset(&self) {}

    #[cfg(feature = "counters")]
    #[inline(always)]
    pub fn count(&self, x: usize) {
        self.0.update(|c| c + x);
    }

    #[cfg(not(feature = "counters"))]
    #[inline(always)]
    pub fn count(&self, _: usize) {}
}

/// Used to profile the performance of various sections of code.
///
/// Timers use the GBA's second hardware timer to count time. They can be stopped and started very
/// cheaply to make sure they're only covering the thing we want to measure.
#[cfg(feature = "timers")]
#[derive(Default)]
pub struct Timer(Cell<u32>);

#[cfg(not(feature = "timers"))]
#[derive(Default)]
pub struct Timer(());

#[cfg(feature = "timers")]
#[derive(Copy, Clone)]
pub struct TimerMark(u16);

#[cfg(not(feature = "timers"))]
#[derive(Copy, Clone)]
pub struct TimerMark;

impl Timer {
    #[cfg(feature = "timers")]
    #[inline(always)]
    pub fn reset(&self) {
        self.0.set(0);
    }

    #[cfg(not(feature = "timers"))]
    #[inline(always)]
    pub fn reset(&self) {}

    #[cfg(feature = "timers")]
    #[inline(always)]
    pub fn start(&self) -> TimerMark {
        // The empty assembly snippets prevent the compiler reordering operations arround the
        // hardware timer register. This is important, because expensive logic being reordered into
        // or out of a timer segment might mean we don't measure the thing we thought we were
        // measuring!
        unsafe {
            core::arch::asm!("");
        }
        let mark = TimerMark(TIMER2_COUNT.read());
        unsafe {
            core::arch::asm!("");
        }
        black_box(());
        mark
    }

    #[cfg(feature = "timers")]
    #[inline(always)]
    pub fn stop(&self, start: TimerMark) {
        black_box(());
        unsafe {
            core::arch::asm!("");
        }
        let d = TIMER2_COUNT.read().saturating_sub(start.0) as u32;
        unsafe {
            core::arch::asm!("");
        }
        self.0.update(|t| t + d);
    }

    #[cfg(not(feature = "timers"))]
    #[inline(always)]
    pub fn start(&self) -> TimerMark {
        TimerMark
    }

    #[cfg(not(feature = "timers"))]
    #[inline(always)]
    pub fn stop(&self, _start: TimerMark) {}
}

/// A set of metrices that may be tracked when profiling the game.
#[derive(Default)]
pub struct Metrics {
    pub pixels_tested: Counter,
    pub pixels_drawn: Counter,
    pub polygons_subdivided: Counter,
    pub polygons_drawn: Counter,
    pub polygons_subclips: Counter,
    pub input_points: Counter,
    pub points_transformed: Counter,
    pub clipped_polygons: Counter,
    pub backface_culls: Counter,
    pub late_backface_culls: Counter,
    pub unculled_but_clipped: Counter,
    pub input_timer: Timer,
    pub phys_timer: Timer,
    pub render_timer: Timer,
    pub cull_timer: Timer,
    pub transform_timer: Timer,
    pub sort_timer: Timer,
    pub tri_fetch_timer: Timer,
    pub clip_timer: Timer,
    pub draw_timer: Timer,
    pub raster_timer: Timer,
}

impl Metrics {
    pub fn new_frame(&mut self) {
        self.pixels_tested.reset();
        self.pixels_drawn.reset();
        self.polygons_subdivided.reset();
        self.polygons_drawn.reset();
        self.polygons_subclips.reset();
        self.input_points.reset();
        self.points_transformed.reset();
        self.clipped_polygons.reset();
        self.backface_culls.reset();
        self.late_backface_culls.reset();
        self.unculled_but_clipped.reset();
        self.input_timer.reset();
        self.phys_timer.reset();
        self.render_timer.reset();
        self.cull_timer.reset();
        self.transform_timer.reset();
        self.sort_timer.reset();
        self.tri_fetch_timer.reset();
        self.clip_timer.reset();
        self.draw_timer.reset();
        self.raster_timer.reset();
    }

    /// Write metrics to the MGBA console log (only works in the MGBA emulator).
    pub fn display(&self) {
        #[cfg(feature = "counters")]
        {
            logln!("--- Counters ---");
            // logln!("pixels_tested: {}", self.pixels_tested.0.get());
            // logln!("pixels_drawn: {}", self.pixels_drawn.0.get());
            logln!("polygons_subdivided: {}", self.polygons_subdivided.0.get());
            logln!("polygons_drawn: {}", self.polygons_drawn.0.get());
            logln!("polygons_subclips: {}", self.polygons_subclips.0.get());
            logln!("input_points: {}", self.input_points.0.get());
            logln!("points_transformed: {}", self.points_transformed.0.get());
            logln!("clipped_polygons: {}", self.clipped_polygons.0.get());
            logln!("backface_culls: {}", self.backface_culls.0.get());
            logln!("late_backface_culls: {}", self.late_backface_culls.0.get());
            logln!(
                "unculled_but_clipped: {}",
                self.unculled_but_clipped.0.get()
            );
        }

        #[cfg(feature = "timers")]
        {
            let ms_between = |time: u16| {
                ((time.max(1) as u64 * 1024 * 1000) / (16_780_000 / 1000)) as f32 * 0.001
            };

            logln!("--- Timings ---");
            logln!(
                "input_timer: {}",
                ms_between(self.input_timer.0.get() as u16)
            );
            logln!("phys_timer: {}", ms_between(self.phys_timer.0.get() as u16));
            logln!(
                "render_timer: {}",
                ms_between(self.render_timer.0.get() as u16)
            );
            logln!("cull_timer: {}", ms_between(self.cull_timer.0.get() as u16));
            logln!(
                "transform_timer: {}",
                ms_between(self.transform_timer.0.get() as u16)
            );
            logln!("sort_timer: {}", ms_between(self.sort_timer.0.get() as u16));
            logln!(
                "tri_fetch_timer: {}",
                ms_between(self.tri_fetch_timer.0.get() as u16)
            );
            logln!("clip_timer: {}", ms_between(self.clip_timer.0.get() as u16));
            logln!("draw_timer: {}", ms_between(self.draw_timer.0.get() as u16));
            logln!(
                "raster_timer: {}",
                ms_between(self.raster_timer.0.get() as u16)
            );
        }
    }
}

/// An easy to use container for static assets.
///
/// It is a requirement that the asset type's representation in ROM is the same as that which the
/// compiler expects. Generally, this means using things like `repr(C)` to pin field order and
/// avoiding platform-specific types like `usize` whose sizes may differ between the host
/// architecture and the GBA.
pub struct Asset<T, B: ?Sized>(pub [T; 0], pub B);

/// Macro to load an asset from ROM. This should compile down to nothing, but it gives us a very
/// convenient layer of type-checking to avoid mistakes.
#[macro_export]
macro_rules! asset {
    ($path:expr => $ty:ty) => {
        bytemuck::try_from_bytes::<$ty>(
            &const { &Asset::<$ty, _>([], *include_bytes!(concat!("../processed/", $path))) }.1,
        )
        .unwrap()
    };
}
#[macro_export]
macro_rules! stage {
    ($path:expr) => {
        AreaHeader::from_bytes_to_stage(&const { util::Asset::<AreaHeader, _>([], *include_bytes!(concat!("../processed/", $path))) }.1)
    };
}

/// A generic way to encapsulate a mutable buffer as global state.
///
/// Please, don't copy this code for use in other projects. It's not a good abstraction, but we use
/// it here because it's fast as hell and we don't care about thread safety.
///
/// # Example
///
/// ```
/// #[unsafe(link_section = "iwram")]
/// static MY_STATE: GlobalState<MyState> = GlobalState::new(MyState::new());
///
/// {
///     let state = unsafe { MY_STATE.get_mut() };
///     state.frobnicate();
/// }
///
/// let state = unsafe { MY_STATE.get() };
/// state.check_was_frobnicated();
/// ```
pub struct GlobalState<T>(UnsafeCell<T>);

unsafe impl<T: Send> Send for GlobalState<T> {}
unsafe impl<T: Send> Sync for GlobalState<T> {}

impl<T> GlobalState<T> {
    pub const fn new(inner: T) -> Self {
        Self(UnsafeCell::new(inner))
    }

    /// SAFETY: I pinky-promise to not access the inner data via `get_mut` while this reference is live.
    #[inline]
    pub unsafe fn get_unchecked(&self) -> &T {
        &*self.0.get()
    }

    /// SAFETY: I pinky-promise to not access the inner data via `get` or `get_mut` while this reference is live.
    #[inline]
    pub unsafe fn get_mut_unchecked(&self) -> &mut T {
        &mut *self.0.get()
    }
}

/// Load a byte from the given pointer + an offset.
///
/// Occasionally, LLVM does stupid codegen things. This function is a workaround.
#[inline(always)]
pub unsafe fn load_offset(base: *const u8, offset: u32) -> u8 {
    #[cfg(target(arch = "arm"))]
    {
        let mut b: u8;
        core::arch::asm!(
            "ldrb {b}, [{base}, {offset}]",
            base = in(reg) base,
            offset = in(reg) offset,
            b = lateout(reg) b,
            options(pure, nostack, readonly, preserves_flags),
        );
        b
    }
    #[cfg(not(target(arch = "arm")))]
    {
        base.add(offset as usize).read()
    }
}

/// Index into the given slice.
///
/// This function exists because we want to toggle bounds checking on and off based on whether we're
/// debugging the game.
// Really, this function should be `unsafe` but it's too annoying
#[inline(always)]
#[track_caller]
pub fn index<T>(slice: &[T], index: usize) -> &T {
    #[cfg(feature = "gotta_go_fast")]
    unsafe {
        slice.get_unchecked(index)
    }
    #[cfg(not(feature = "gotta_go_fast"))]
    &slice[index]
}

// Really, this function should be `unsafe` but it's too annoying
#[inline(always)]
#[track_caller]
pub fn index_mut<T>(slice: &mut [T], index: usize) -> &mut T {
    #[cfg(feature = "gotta_go_fast")]
    unsafe {
        slice.get_unchecked_mut(index)
    }
    #[cfg(not(feature = "gotta_go_fast"))]
    &mut slice[index]
}

/// Determine the axis list that most closely aligns with the camera's orientation.
///
/// See the comment in `stage.rs` for more information.
#[inline]
pub fn closest_axis<'a, T>(
    axes: &'a OrderedAxes<T>,
    cam_output: &CameraOutput,
) -> (&'a T, Vec3<F32>, F32) {
    let axes = [
        (&axes.neg_x, -Vec3::unit_x(), -cam_output.camera.pos.x),
        (&axes.pos_x, Vec3::unit_x(), cam_output.camera.pos.x),
        (&axes.neg_y, -Vec3::unit_y(), -cam_output.camera.pos.y),
        (&axes.pos_y, Vec3::unit_y(), cam_output.camera.pos.y),
        (&axes.neg_z, -Vec3::unit_z(), -cam_output.camera.pos.z),
        (&axes.pos_z, Vec3::unit_z(), cam_output.camera.pos.z),
    ];
    let (axis, dir, offset) = axes
        .iter()
        .max_by_key(|(_, dir, _)| cam_output.dir.dot(*dir))
        .unwrap();
    (axis, *dir, *offset)
}

/// Same as `closest_axis`, but slightly faster for figures.
#[inline]
pub fn closest_axis_figure<'a>(
    axes: &'a OrderedAxes<&'static [AxisElem]>,
    cam_output: &CameraOutput,
    transform: &Transform,
) -> (&'a [AxisElem], Vec3<F32>) {
    let cam_dir = transform.transform_dir_rev(cam_output.dir);
    let axes = [
        (axes.neg_x, -Vec3::unit_x()),
        (axes.pos_x, Vec3::unit_x()),
        (axes.neg_y, -Vec3::unit_y()),
        (axes.pos_y, Vec3::unit_y()),
        (axes.neg_z, -Vec3::unit_z()),
        (axes.pos_z, Vec3::unit_z()),
    ];
    *axes
        .iter()
        .max_by_key(|(_, dir)| cam_dir.dot(*dir))
        .unwrap()
}

/// Forces the given function's machine code to be placed within IWRAM, the GBA's fast on-chip
/// memory.
#[inline(never)]
#[cfg_attr(platform = "gba", unsafe(link_section = ".fast_text"))]
#[cfg_attr(platform = "gba", instruction_set(arm::a32))]
pub fn in_iwram<R>(f: impl FnOnce() -> R) -> R {
    f()
}

/// Forces the given function's machine code to be placed in ROM, which is slower than IWRAM. This
/// is desirable for things that sit within code that's otherwise in IWRAM but are only rarely
/// executed.
#[inline(never)]
#[cfg_attr(platform = "gba", unsafe(link_section = ".text"))]
#[cfg_attr(platform = "gba", instruction_set(arm::a32))]
pub fn in_rom<R>(f: impl FnOnce() -> R) -> R {
    f()
}

/// Execute code in whatever memory is the default for the context in which it's called.
#[inline(always)]
pub fn in_default<R>(f: impl FnOnce() -> R) -> R {
    f()
}

/// Generate a random fixed-point number.
#[inline]
pub fn rand() -> F32 {
    fn next(x: u32) -> u32 {
        // Linear Congruent Generator (https://en.wikipedia.org/wiki/Linear_congruential_generator)
        ((x * 1103515245 + 12345) >> 16) % (1 << 16)
    }

    let new;

    #[cfg(platform = "gba")]
    {
        #[unsafe(link_section = ".iwram")]
        static RAND: GbaCell<u32> = GbaCell::new(12345);
        new = next(RAND.read());
        RAND.write(new);
    }

    #[cfg(not(target_os = "none"))]
    {
        use core::sync::atomic::{AtomicU32, Ordering};
        static RAND: AtomicU32 = AtomicU32::new(12345);
        new = next(RAND.load(Ordering::Relaxed));
        RAND.store(new, Ordering::Relaxed);
    }

    #[cfg(not(target_has_atomic_load_store))]
    unsafe {
        static mut RAND: u32 = 12345;
        new = next(RAND);
        RAND = new;
    }

    F32::from_int(new as i32 % 256) / 256
}

// Various attempts at fast loading/storing of data using the ARM32's load-multiple / store-multiple
// instructions. For various reasons, ldm/stm are quite difficult to convince compilers to use. This
// is not the compiler's fault, the instructions simply weren't very well thought through and mostly
// only get used for manual implementation of things like memset/memcpy. aarch64 fixes this.

#[inline(always)]
unsafe fn load32_slot0(p: *const i32) -> (i32, i32, i32) {
    let (a, b, c): (i32, i32, i32);
    #[cfg(target(arch = "arm"))]
    {
        core::arch::asm!(
            "ldmia {0}, {{r0, r1, r2}}",
            in(reg) p, lateout("r0") a, lateout("r1") b, lateout("r2") c,
            options(pure, nostack, readonly, preserves_flags),
        );
    }
    #[cfg(not(target(arch = "arm")))]
    {
        a = p.add(0).read();
        b = p.add(1).read();
        c = p.add(2).read();
    }
    (a, b, c)
}

#[inline(always)]
unsafe fn load32_slot1(p: *const i32) -> (i32, i32, i32) {
    let (a, b, c): (i32, i32, i32);
    #[cfg(target(arch = "arm"))]
    {
        core::arch::asm!(
            "ldmia {0}, {{r3, r4, r5}}",
            in(reg) p, lateout("r3") a, lateout("r4") b, lateout("r5") c,
            options(pure, nostack, readonly, preserves_flags),
        );
    }
    #[cfg(not(target(arch = "arm")))]
    {
        a = p.add(0).read();
        b = p.add(1).read();
        c = p.add(2).read();
    }
    (a, b, c)
}

#[inline(always)]
unsafe fn load32_slot2(p: *const i32) -> (i32, i32, i32) {
    let (a, b, c): (i32, i32, i32);
    #[cfg(target(arch = "arm"))]
    {
        core::arch::asm!(
            "ldmia {0}, {{r7, r8, r9}}",
            in(reg) p, lateout("r7") a, lateout("r8") b, lateout("r9") c,
            options(pure, nostack, readonly, preserves_flags),
        );
    }
    #[cfg(not(target(arch = "arm")))]
    {
        a = p.add(0).read();
        b = p.add(1).read();
        c = p.add(2).read();
    }
    (a, b, c)
}

pub trait LoadMultiple {
    fn load<const SLOT: usize>(&self) -> Self;
}

impl<const N: i64> LoadMultiple for Vec3<F<i32, N>> {
    #[inline(always)]
    fn load<const SLOT: usize>(&self) -> Self {
        let (x, y, z) = if SLOT == 0 {
            unsafe { load32_slot0(self as *const _ as *const _) }
        } else if SLOT == 1 {
            unsafe { load32_slot1(self as *const _ as *const _) }
        } else {
            unsafe { load32_slot2(self as *const _ as *const _) }
        };
        Vec3 {
            x: F::<i32, N>::from_raw::<N>(x),
            y: F::<i32, N>::from_raw::<N>(y),
            z: F::<i32, N>::from_raw::<N>(z),
        }
    }
}

/// Step `a` toward `b` by amount `by`.
#[inline]
pub fn step_toward(a: F32, b: F32, by: F32) -> F32 {
    let sign = if b > a { F32::one() } else { -F32::one() };

    if (b - a) * sign < by {
        b
    } else {
        a + by * sign
    }
}

/// Modulate an angle around a circle.
#[inline]
fn modulate_spherical(a: F32) -> F32 {
    if a > F32::from_f32(TAU) {
        a - F32::from_f32(TAU)
    } else if a < F32::zero() {
        a + F32::from_f32(TAU)
    } else {
        a
    }
}

/// Like [`step_toward`], except specifically designed for stepping angles without angle overflow.
#[inline]
pub fn spherical_step_toward(a: F32, b: F32, by: F32) -> F32 {
    let b = modulate_spherical(b);
    let b = if (b - a).abs() < F32::from_f32(TAU * 0.5) {
        b
    } else if b > a {
        b - F32::from_f32(TAU)
    } else {
        b + F32::from_f32(TAU)
    };
    let a = step_toward(a, b, by);
    modulate_spherical(a)
}

/// Like [`spherical_step_toward`], except performs proportional lerping instead of fixed-size
/// stepping.
#[inline]
pub fn spherical_lerp_toward(a: F32, b: F32, by: F32) -> F32 {
    let b = modulate_spherical(b);
    let b = if (b - a).abs() < F32::from_f32(TAU * 0.5) {
        b
    } else if b > a {
        b - F32::from_f32(TAU)
    } else {
        b + F32::from_f32(TAU)
    };
    let a = Lerp::lerp(a, b, by);
    modulate_spherical(a)
}

/// Provides fast paths for vector normalisation in cases where precision doesn't matter as much.
pub trait NormalizeFast {
    fn normalized_fast(self) -> Self;
}

impl<const N: i64> NormalizeFast for Vec2<F<i32, N>> {
    #[inline]
    fn normalized_fast(self) -> Self {
        self * self.magnitude_squared().sqrt().recip()
    }
}

impl<const N: i64> NormalizeFast for Vec3<F<i32, N>> {
    #[inline]
    fn normalized_fast(self) -> Self {
        self * self.magnitude_squared().sqrt().recip()
    }
}
