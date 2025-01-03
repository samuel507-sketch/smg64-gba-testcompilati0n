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
    keys::KeyMgr,
    menu::Menu,
    player::Player,
    scene::{Figure, ParticleKind, Pos, Scene, Vel},
    texture::TextureId,
    ui::{Text, Ui, UiElement},
    util::{
        in_default, in_iwram, in_rom, index, index_mut, rand, spherical_lerp_toward,
        spherical_step_toward, step_toward, Asset, GlobalState, LoadMultiple, Metrics,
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

use alloc::boxed::Box;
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

pub const DEBUG_TOOLS: bool = true;
pub const DEBUG_SUBDIVISION: bool = false;
pub const DEBUG_COLLISION: bool = false;
// The size below which small triangles should be flat-shaded
pub const SMALL_FLAT_SIZE: Option<i32> = None; //Some(24);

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

fn halt(enable: bool) {
    const HALTCNT: *mut u8 = 0x0400_0301 as *mut u8;
    unsafe {
        HALTCNT.write((enable as u8) << 7);
    }
}

pub struct Game<E: Env> {
    pub config: Config,
    metrics: Metrics,
    scene: &'static mut Scene,
    ui: &'static mut Ui,
    menu: Option<Menu>,
    flip: bool,
    tick: u32,
    phantom: PhantomData<E>,
}

impl<E: Env> Game<E> {
    #[inline(always)]
    pub fn init() -> Self {
        figure::init();
        audio::init();

        draw::set_palette(&color_constants().palette);

        Self {
            config: Config {
                textures: true,
                show_fps: false,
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

    #[inline]
    // #[inline(never)]
    // #[cfg_attr(platform = "gba", link_section = ".fast_text")]
    // #[cfg_attr(platform = "gba", instruction_set(arm::a32))]
    pub fn next_frame(&mut self, fb: Fb<E>, keys: KeyMgr, dt: F32, frame_end: Option<u16>) {
        self.metrics.new_frame();

        let input_start = self.metrics.input_timer.start();
        {
            if let Some(m) = &mut self.menu {
                // if DEBUG_TOOLS && keys.pressed().select() {
                //     scene.change_segment_set(
                //         (scene.segment_set + 1) % scene.stage.segment_sets.len() as u16,
                //     );
                // }
                // Change stages (debug
                if DEBUG_TOOLS {
                    let stages = [
                        StageId::Castle,
                        StageId::CastleInterior,
                        StageId::CastleBasement,
                        StageId::CastleCourtyard,
                        StageId::BobombBattlefield,
                        StageId::WhompsFortress,
                        StageId::CoolCoolMountain,
                        StageId::JollyRogerBay,
                        StageId::BowserInTheDarkWorld,
                        StageId::PeachsSlide,
                        StageId::TallTallMountain,
                        StageId::TickTockClock,
                    ];
                    if keys.pressed().r() {
                        self.scene.change(
                            *stages
                                .iter()
                                .cycle()
                                .skip_while(|s| **s != self.scene.stage_id)
                                .nth(1)
                                .unwrap(),
                        );
                    } else if keys.pressed().l() {
                        self.scene.change(
                            *stages
                                .iter()
                                .rev()
                                .cycle()
                                .skip_while(|s| **s != self.scene.stage_id)
                                .nth(1)
                                .unwrap(),
                        );
                    }
                }

                if !m.update::<E>(&keys, self.scene, &mut self.config, self.ui) {
                    unsafe { Audio::global().play_sfx(SoundId::MenuPause) };
                    self.menu = None;
                }
            } else if keys.pressed().start() {
                unsafe { Audio::global().play_sfx(SoundId::MenuPause) };
                self.menu = Some(Menu::new())
            } else {
                self.scene.handle_input(dt, &keys);
            }
        }
        self.metrics.input_timer.stop(input_start);

        // Physics
        if self.menu.is_none() {
            let phys_start = self.metrics.phys_timer.start();
            self.scene.tick(dt);
            self.metrics.phys_timer.stop(phys_start);
        }

        // Rendering
        let render_start = self.metrics.render_timer.start();
        {
            // fb.clear(color_constants().sky, &config);
            fb.apply_background(
                &self.scene.stage.background,
                self.scene.camera.ori.xy(),
                &self.config,
            );

            #[cfg(feature = "capture_frame")]
            for _ in 0..20000 {
                black_box(());
            }

            self.scene.render(fb, &self.config, &self.metrics);
        }
        self.metrics.render_timer.stop(render_start);

        keys::end_tick();

        // UI

        let mut row = 0;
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

        if let Some(player) = self.scene.player() {
            for e in UiElement::healthbar(player.health, Vec2::new(200, 8)) {
                self.ui.add_element(e);
            }
        }

        self.ui.update();

        if self.tick % 16 == 0 {
            self.metrics.display();
        }

        unsafe { Audio::global().set_playback_speed(F32::from_f32(self.config.game_speed)) };

        self.tick += 1;
    }
}

pub trait Env {
    const W: usize;
    const H: usize;
    const STRIDE: usize;
    const ROWS: usize;
    fn screen_heights() -> &'static [usize];
}
