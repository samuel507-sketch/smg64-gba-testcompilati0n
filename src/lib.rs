#![feature(
    generic_const_exprs,
    inline_const,
    cfg_target_compact,
    let_chains,
    optimize_attribute,
    maybe_uninit_uninit_array,
    impl_trait_in_assoc_type,
    option_take_if,
    cell_update,
    closure_track_caller,
    const_fn_floating_point_arithmetic,
    core_intrinsics,
    const_trait_impl,
    cfg_target_has_atomic
)]
#![allow(incomplete_features, internal_features)]
#![cfg_attr(target_os = "none", no_std)]

extern crate alloc;

pub mod audio;
pub mod billboard;
pub mod camera;
pub mod config;
pub mod draw;
pub mod ecs;
pub mod enemy;
pub mod figure;
pub mod keys;
pub mod menu;
pub mod phys;
pub mod player;
pub mod scene;
pub mod stage;
pub mod texture;
pub mod ui;
pub mod util;

use crate::{
    audio::{ActionSfx, Audio, SoundId},
    camera::{Camera, CameraMode, CameraOutput},
    config::Config,
    draw::{color_constants, Fb, FillData},
    ecs::{Id, Joinable as _},
    enemy::Enemy,
    keys::{Key, KeyMgr},
    menu::Menu,
    player::Player,
    scene::{Entity, Figure, ParticleKind, Pos, Scene, Vel},
    texture::TextureId,
    ui::{Text, Ui, UiElement},
    util::{
        in_default, in_iwram, in_rom, index, index_mut, rand, spherical_lerp_toward,
        spherical_step_toward, step_toward, Asset, GlobalState, LoadMultiple, Metrics,
        NormalizeFast,
    },
};
use common::{
    AxisElem, Background, Billboard, Event, FigureModel, FigureModelId, ModelPoint, ModelVert,
    NodeKind, OrderedAxes, Sound, Stage, StageId, StageTri, Surface, SurfaceKind, Texture,
    TransitionKind,
};
use math::{
    transform::{recip, view_clip, Edge, Plane, Transform, Vertex},
    F, F16, F32,
};

type F32_10 = F<i32, 10>;

use alloc::{boxed::Box, vec, vec::Vec};
use arrayvec::ArrayVec;
use core::{
    cell::UnsafeCell,
    f32::consts::TAU,
    fmt::{self, Write as _},
    hint::black_box,
    intrinsics::{likely, unlikely},
    marker::PhantomData,
    mem::MaybeUninit,
};
use gba::prelude::*;
use micromath::F32Ext;
use vek::*;

// A series of compile-time flags that allow enabling various debugging tools.

/// Whether key-activated debugging is built into the game ROM.
pub const DEBUG_TOOLS: bool = true;
/// Whether subdivision debugging is enabled.
pub const DEBUG_SUBDIVISION: bool = false;
/// Whether collision check debugging is enabled.
pub const DEBUG_COLLISION: bool = false;

/// The size below which small triangles should be flat-shaded.
///
/// In some circumstances this might represent a small performance improvement, but in practice it doesn't help much.
pub const SMALL_FLAT_SIZE: Option<i32> = None; //Some(24);

/// A macro used to log to the MGBA console.
#[macro_export]
macro_rules! logln {
    ($($x:tt)*) => {
        #[cfg(target_os = "none")]
        in_rom(|| {
            use core::fmt::{self, Write as _};
            if let Ok(mut logger) = MgbaBufferedLogger::try_new(MgbaMessageLevel::Info) {
                writeln!(logger, $($x)*).unwrap()
            }
        });
        #[cfg(not(target_os = "none"))]
        in_rom(|| println!($($x)*));
    };
}

/// The platform environment.
///
/// SM64 GBA is semi-portable and can run on the GBA, or the PC. This trait allows aspects of the game to be configured based
/// on the environment provided by the platform. For example, screen sizes are different on each platform.
pub trait Env {
    /// The width of the drawable framebuffer, in pixels.
    const W: usize;
    /// The height of the drawable framebuffer, in pixels.
    const H: usize;
    /// The distance, in pixels, between sequential rows of the framebuffer in memory.
    const STRIDE: usize;
    const ROWS: usize;
    /// Determines the maximum acceptable affine texture warp. If a triangle's texture is warped more than this threshold, the
    /// game will attempt to subdivide it.
    const MAX_WARP: f32 = 1.0;

    /// A list of vertical screen resolutions that the game might be configured to use.
    fn screen_heights() -> &'static [usize];
}

/// The top-level game state. Everything lives in here!
pub struct Game<E: Env> {
    pub config: Config,
    metrics: Metrics,
    scene: &'static mut Scene,
    ui: &'static mut Ui,
    /// The pause menu state.
    menu: Option<Menu>,
    /// Controls which framebuffer is currently being shown to the screen.
    flip: bool,
    /// The game tick number. Every frame, this increments.
    tick: u32,
    phantom: PhantomData<E>,
}

impl<E: Env> Game<E> {
    /// Create and initialise the game state. Happens once during startup.
    #[inline(always)]
    pub fn init() -> Self {
        // Prepare the audio subsystem
        audio::init();

        // Set the drawing palette to the default palette
        draw::set_palette(&color_constants().palette);

        Self {
            // Default configuration
            config: Config {
                textures: true,
                show_fps: true,
                show_pos: false,
                double_hres: false,
                screen_height: E::screen_heights()[0],
                game_speed: 1.0,
                view_distance: None,
            },
            metrics: Metrics::default(),
            // SAFETY: Only called once (TODO: Move this invariant to caller)
            scene: unsafe { Scene::global(StageId::Castle) },
            // SAFETY: Only called once (TODO: Move this invariant to caller)
            ui: unsafe { Ui::global() },
            menu: None,
            flip: false,
            tick: 0,
            phantom: PhantomData,
        }
    }

    /// Perform the next frame. This includes a game tick, and rendering.
    #[inline(always)]
    // #[inline(never)]
    // #[cfg_attr(platform = "gba", link_section = ".fast_text")]
    // #[cfg_attr(platform = "gba", instruction_set(arm::a32))]
    pub fn next_frame(&mut self, fb: Fb<E>, keys: KeyMgr, dt: F32, frame_end: Option<u16>) {
        self.metrics.new_frame();

        // Handle key input
        let input_start = self.metrics.input_timer.start();
        {
            // If the game is paused, forward inputs to the menu instead
            if let Some(m) = &mut self.menu {
                draw::set_palette(&color_constants().paused_palette);
                if !m.update::<E>(&keys, self.scene, &mut self.config, self.ui) {
                    unsafe { Audio::global().play_sfx(SoundId::MenuPause) };
                    self.menu = None;
                }
            } else if keys.pressed().start() {
                // Open the menu when start is pressed
                unsafe { Audio::global().play_sfx(SoundId::MenuPause) };
                self.menu = Some(Menu::new())
            } else {
                // Have the game scene handle inputs otherwise
                self.scene.handle_input(dt, keys);
            }
        }
        self.metrics.input_timer.stop(input_start);

        // Tick scene physics, but only if we're not paused
        if self.menu.is_none() {
            let phys_start = self.metrics.phys_timer.start();
            self.scene.tick(dt);
            self.metrics.phys_timer.stop(phys_start);
        }

        // Rendering
        let render_start = self.metrics.render_timer.start();
        {
            // Just writing a constant colour as the game background can be slightly faster
            // fb.clear(color_constants().sky, &config);

            // Render the current stage's background to the framebuffer
            // TODO: Skip doing this for stages for which the sky is not visible
            fb.apply_background(
                &self.scene.stage.background,
                self.scene.camera.ori.xy(),
                &self.config,
            );

            // Just used to artificially delay the frame if we're doing a slow frame capture
            #[cfg(feature = "capture_frame")]
            for _ in 0..20000 {
                black_box(());
            }

            // Render the rest of the scene
            self.scene.render(fb, &self.config, &self.metrics);
        }
        self.metrics.render_timer.stop(render_start);

        // UI
        let mut row = 0;

        // Draw the FPS
        if let Some(frame_end) = frame_end
            && self.config.show_fps
        {
            let fps = F::<i32, 12>::from_int(16_780_000 / 1024) / frame_end.max(1) as i32;

            let mut text = Text::<16>::new();
            write!(&mut text, "\x1A {:.2}", fps.to_f32()).unwrap();
            text.as_elements(Vec2::new(10, 10 + row * 10))
                .for_each(|e| self.ui.add_element(e));
            row += 1;
        }

        // Draw the player position
        if self.config.show_pos {
            // Get the position of the player or, if there is none, the camera
            let pos = self
                .scene
                .entities
                .join(&*self.scene.pos_store)
                .get(self.scene.player_id)
                .map(|p| **p)
                .unwrap_or_else(|| self.scene.camera.pos);
            let mut text = Text::<32>::new();
            let p = pos.map(|e| e.to_f32());
            write!(&mut text, "\x15 x:{:.2} y:{:.2} z:{:.2}", p.x, p.y, p.z).unwrap();
            text.as_elements(Vec2::new(10, 10 + row * 10))
                .for_each(|e| self.ui.add_element(e));
            // row += 1;
        }

        // Draw the player's health bar
        if let Some(player) = self.scene.player() {
            for e in UiElement::healthbar(player.health, Vec2::new(200, 8)) {
                self.ui.add_element(e);
            }
        }

        // Update the UI state for this frame
        self.ui.update();

        // If metrics have been enabled, log metrics to the MGBA console periodically
        if self.tick % 16 == 0 {
            self.metrics.display();
        }

        // Set the game's audio speed. This should probably be done only when a change occurs
        unsafe { Audio::global().set_playback_speed(F32::from_f32(self.config.game_speed)) };

        self.tick += 1;
    }
}
