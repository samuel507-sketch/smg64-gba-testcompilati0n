//! Code for playing sound effects and music.

use super::*;

/// IDs for all possible in-game sounds effects.
#[derive(Copy, Clone, PartialEq)]
pub enum SoundId {
    BobBg,
    CastleBg,
    DddBg,
    SnBg,
    KrBg,
    PssBg,
    MarioYah,
    MarioWah,
    MarioYahoo,
    MarioHooHoo,
    MarioOoph,
    MarioHurt,
    LarryHuh,
    LarryHooHoo,
    LarryHahaa,
    LarryYahahaha,
    MarioStepGrass,
    JoshHuh,
    JoshDum,
    JoshHippo,
    JoshHahn,
    JoshBonk,
    WaggyYah,
    WaggyHey,
    WaggyHahawl,
    WaggyHwaah,
    WarloHau,
    WarloHuh,
    WarloWahaa,
    WarloWuaa,
    CameraZoomIn,
    CameraZoomOut,
    CollectCoin,
    CollectStar,
    EnterStage,
    KickedOut,
    WarpPipe,
    MenuPause,
    MenuChange,
    DoorOpen,
    DoorClose,
    GroundPound,
    GoombaFlatten,
    GoombaDeath,
    Sliding,
    BigSplash,
}

/// IDs for generic sound effects that relate to actions performed by the player.
#[derive(Debug)]
pub enum ActionSfx {
    Footstep,
    Jump(u8),
    LongJump,
    BackFlip,
    WallJump,
    Dive,
    Bonk,
    Hurt,
}

/// Transform a generic `ActionSfx` into a specific sound effect ID for the given `FigureModelId`.
///
/// This is used to give different characters different voices.
pub fn map_action_sfx(model_id: FigureModelId, sfx: ActionSfx) -> Option<SoundId> {
    match (model_id, sfx) {
        // Mario
        (FigureModelId::Mario, ActionSfx::Footstep) => Some(SoundId::MarioStepGrass),
        (FigureModelId::Mario, ActionSfx::LongJump) => Some(SoundId::MarioYahoo),
        (FigureModelId::Mario, ActionSfx::BackFlip) => Some(SoundId::MarioWah),
        (FigureModelId::Mario, ActionSfx::Jump(0)) => Some(SoundId::MarioWah),
        (FigureModelId::Mario, ActionSfx::Jump(1)) => Some(SoundId::MarioYah),
        (FigureModelId::Mario, ActionSfx::Jump(_)) => Some(SoundId::MarioYahoo),
        (FigureModelId::Mario, ActionSfx::WallJump) => Some(SoundId::MarioWah),
        (FigureModelId::Mario, ActionSfx::Dive) => Some(SoundId::MarioHooHoo),
        (FigureModelId::Mario, ActionSfx::Bonk) => Some(SoundId::MarioOoph),
        (FigureModelId::Mario, ActionSfx::Hurt) => Some(SoundId::MarioHurt),
        #[allow(unreachable_patterns)]
        (FigureModelId::Mario, sfx) => panic!("mario should have an assigned sfx for {sfx:?}"),

        // Larry
        (FigureModelId::Larry, ActionSfx::LongJump) => Some(SoundId::LarryHahaa),
        (FigureModelId::Larry, ActionSfx::BackFlip) => Some(SoundId::LarryHuh),
        (FigureModelId::Larry, ActionSfx::Jump(0)) => Some(SoundId::LarryHuh),
        (FigureModelId::Larry, ActionSfx::Jump(1)) => Some(SoundId::LarryHooHoo),
        (FigureModelId::Larry, ActionSfx::Jump(_)) => Some(SoundId::LarryHahaa),
        (FigureModelId::Larry, ActionSfx::WallJump) => Some(SoundId::LarryHuh),
        (FigureModelId::Larry, ActionSfx::Dive) => Some(SoundId::LarryYahahaha),

        // Yoshi
        (FigureModelId::Yoshi, ActionSfx::LongJump) => Some(SoundId::JoshHippo),
        (FigureModelId::Yoshi, ActionSfx::BackFlip) => Some(SoundId::JoshHuh),
        (FigureModelId::Yoshi, ActionSfx::Jump(0)) => Some(SoundId::JoshHuh),
        (FigureModelId::Yoshi, ActionSfx::Jump(1)) => Some(SoundId::JoshDum),
        (FigureModelId::Yoshi, ActionSfx::Jump(_)) => Some(SoundId::JoshHippo),
        (FigureModelId::Yoshi, ActionSfx::WallJump) => Some(SoundId::JoshHuh),
        (FigureModelId::Yoshi, ActionSfx::Dive) => Some(SoundId::JoshHahn),
        (FigureModelId::Yoshi, ActionSfx::Bonk) => Some(SoundId::JoshBonk),

        // Luigi
        (FigureModelId::Luigi, ActionSfx::LongJump) => Some(SoundId::WaggyHahawl),
        (FigureModelId::Luigi, ActionSfx::BackFlip) => Some(SoundId::WaggyYah),
        (FigureModelId::Luigi, ActionSfx::Jump(0)) => Some(SoundId::WaggyYah),
        (FigureModelId::Luigi, ActionSfx::Jump(1)) => Some(SoundId::WaggyHey),
        (FigureModelId::Luigi, ActionSfx::Jump(_)) => Some(SoundId::WaggyHahawl),
        (FigureModelId::Luigi, ActionSfx::WallJump) => Some(SoundId::WaggyYah),
        (FigureModelId::Luigi, ActionSfx::Dive) => Some(SoundId::WaggyHwaah),

        // Wario
        (FigureModelId::Wario, ActionSfx::LongJump) => Some(SoundId::WarloWahaa),
        (FigureModelId::Wario, ActionSfx::BackFlip) => Some(SoundId::WarloHau),
        (FigureModelId::Wario, ActionSfx::Jump(0)) => Some(SoundId::WarloHau),
        (FigureModelId::Wario, ActionSfx::Jump(1)) => Some(SoundId::WarloHuh),
        (FigureModelId::Wario, ActionSfx::Jump(_)) => Some(SoundId::WarloWahaa),
        (FigureModelId::Wario, ActionSfx::WallJump) => Some(SoundId::WarloHau),
        (FigureModelId::Wario, ActionSfx::Dive) => Some(SoundId::WarloWuaa),

        (_, ActionSfx::Footstep) => Some(SoundId::MarioStepGrass),
        _ => None,
    }
}

/// Load the sound effect data with the given ID from the game ROM.
pub fn load(id: SoundId) -> Sound<'static> {
    use common::sounds as s;
    match id {
        SoundId::BobBg => asset!("bob_bg.data" => s::BobBg).as_sound(),
        SoundId::CastleBg => asset!("castle_bg.data" => s::CastleBg).as_sound(),
        SoundId::DddBg => asset!("ddd_bg.data" => s::DddBg).as_sound(),
        SoundId::SnBg => asset!("sn_bg.data" => s::SnBg).as_sound(),
        SoundId::KrBg => asset!("kr_bg.data" => s::KrBg).as_sound(),
        SoundId::PssBg => asset!("pss_bg.data" => s::PssBg).as_sound(),
        SoundId::MarioYah => asset!("mario_yah.data" => s::MarioYah).as_sound(),
        SoundId::MarioWah => asset!("mario_wah.data" => s::MarioWah).as_sound(),
        SoundId::MarioYahoo => asset!("mario_yahoo.data" => s::MarioYahoo).as_sound(),
        SoundId::MarioHooHoo => asset!("mario_hoohoo.data" => s::MarioHooHoo).as_sound(),
        SoundId::MarioOoph => asset!("mario_ooph.data" => s::MarioOoph).as_sound(),
        SoundId::MarioHurt => asset!("mario_hurt.data" => s::MarioHurt).as_sound(),
        SoundId::LarryHuh => asset!("larry_huh.data" => s::LarryHuh).as_sound(),
        SoundId::LarryHooHoo => asset!("larry_hoohoo.data" => s::LarryHooHoo).as_sound(),
        SoundId::LarryHahaa => asset!("larry_hahaa.data" => s::LarryHahaa).as_sound(),
        SoundId::LarryYahahaha => asset!("larry_yahahaha.data" => s::LarryYahahaha).as_sound(),

        //Josh
        SoundId::JoshHuh => asset!("josh_huh.data" => s::JoshHuh).as_sound(),
        SoundId::JoshDum => asset!("josh_dum.data" => s::JoshDum).as_sound(),
        SoundId::JoshHippo => asset!("josh_hippo.data" => s::JoshHippo).as_sound(),
        SoundId::JoshHahn => asset!("josh_hahn.data" => s::JoshHahn).as_sound(),
        SoundId::JoshBonk => asset!("josh_bonk.data" => s::JoshBonk).as_sound(),
        //Waggy
        SoundId::WaggyYah => asset!("waggy_yah.data" => s::WaggyYah).as_sound(),
        SoundId::WaggyHey => asset!("waggy_hey.data" => s::WaggyHey).as_sound(),
        SoundId::WaggyHahawl => asset!("waggy_hahawl.data" => s::WaggyHahawl).as_sound(),
        SoundId::WaggyHwaah => asset!("waggy_hwaah.data" => s::WaggyHwaah).as_sound(),
        //Warlo
        SoundId::WarloHau => asset!("warlo_hau.data" => s::WarloHau).as_sound(),
        SoundId::WarloHuh => asset!("warlo_huh.data" => s::WarloHuh).as_sound(),
        SoundId::WarloWahaa => asset!("warlo_wahaa.data" => s::WarloWahaa).as_sound(),
        SoundId::WarloWuaa => asset!("warlo_wuaa.data" => s::WarloWuaa).as_sound(),

        SoundId::CameraZoomIn => asset!("camera_zoom_in.data" => s::CameraZoomIn).as_sound(),
        SoundId::CameraZoomOut => asset!("camera_zoom_out.data" => s::CameraZoomOut).as_sound(),

        SoundId::CollectCoin => asset!("collect_coin.data" => s::CollectCoin).as_sound(),
        SoundId::CollectStar => asset!("collect_star.data" => s::CollectStar).as_sound(),
        SoundId::EnterStage => asset!("enter_stage.data" => s::EnterStage).as_sound(),
        SoundId::KickedOut => asset!("kicked_out.data" => s::KickedOut).as_sound(),
        SoundId::WarpPipe => asset!("warp_pipe.data" => s::WarpPipe).as_sound(),
        SoundId::MenuPause => asset!("menu_pause.data" => s::MenuPause).as_sound(),
        SoundId::MenuChange => asset!("menu_change.data" => s::MenuChange).as_sound(),
        SoundId::DoorOpen => asset!("door_open.data" => s::DoorOpen).as_sound(),
        SoundId::DoorClose => asset!("door_close.data" => s::DoorClose).as_sound(),
        SoundId::MarioStepGrass => asset!("mario_step_grass.data" => s::MarioStepGrass).as_sound(),
        SoundId::GroundPound => asset!("ground_pound.data" => s::GroundPound).as_sound(),
        SoundId::GoombaFlatten => asset!("goomba_flatten.data" => s::GoombaFlatten).as_sound(),
        SoundId::GoombaDeath => asset!("goomba_death.data" => s::GoombaDeath).as_sound(),
        SoundId::Sliding => asset!("sliding.data" => s::Sliding).as_sound(),
        SoundId::BigSplash => asset!("big_splash.data" => s::BigSplash).as_sound(),
    }
}

/// How many CPU cycles are in a single screen vblank?
const VBLANK_CYCLES: u32 = 280896;

/// At what rate (in samples per second) should the DSP be playing sound samples?
const SAMPLE_RATE_HZ: u32 = 10512; // Chosen to line up with vblank with an integer buffer size of a multiple of 16

/// How large do the sound sample buffers need to be in order to only need more data to be loaded in once per vblank?
const BUFFER_SIZE: usize = (SAMPLE_RATE_HZ * VBLANK_CYCLES / (1 << 24) + 1) as usize;
const _: () = assert!(BUFFER_SIZE == 176); // Check our maths

/// How many CPU cycles occur in a second?
const CLOCK_HZ: u32 = 1 << 24;

/// How many cycles elapse for each sound sample?
const CYCLES_PER_SAMPLE: u32 = CLOCK_HZ / SAMPLE_RATE_HZ;

/// How many samples need to be loaded into the sound sample buffers per vblank to keep them full?
const SAMPLES_PER_VBLANK: u32 = VBLANK_CYCLES / CYCLES_PER_SAMPLE;
const _: () = assert!(SAMPLES_PER_VBLANK == 176); // Check our maths

/// How many independent sound channels are there?
///
/// This represents the number of sounds that can be played at the same time. Note that larger numbers means marginally
/// more work for the CPU (and hence, a lower framerate), although some effort is made to avoid doing work for channels that
/// are currently empty.
const CHANNELS: usize = 4;

/// The sound channel that is reserved for background music.
///
/// Reserving a channel ensures that background music never gets interrupted by another sound effect.
const BG_CHANNEL: usize = 0;

/// Represents the global audio state.
#[repr(C, align(4))]
pub struct Audio {
    /// The post-summation sound data that will be fed to the DSP.
    ///
    /// To combine multiple sounds together, their audio samples need to be summed. These buffers contain the audio data after
    /// summation (also known as 'mixing') has occurred.
    ///
    /// Because the DSP has an insatiable appetite and constantly needs to be fed data without delay, we use two buffers and
    /// switch between them every VBLANK. While one buffer is being read from by the DSP, the other buffer has data for the next
    /// VBLANK period being loaded into it after mixing.
    bufs: [[i8; BUFFER_SIZE]; 2],
    /// Controls which of the two buffers is currently being fed to the DSP.
    buf_toggle: bool,
    /// The sound channel data.
    channels: [Option<PlayingSound>; CHANNELS],
    /// How fast should audio be played? Lower numbers slow down the music, which can be desirable if we're running in an
    /// emulator at higher than normal speed, preventing music sounding sped up.
    playback_speed: F32,
}

/// Clip samples to a multiple of vblanks, to avoid clipping when looping
fn clip_to_vblank(skip_rate: F32, samples: &[i8]) -> &[i8] {
    // let skipped_samples_per_vblank = (skip_rate * SAMPLES_PER_VBLANK as i32 + F32::one()).int() as usize;
    // &samples[..samples.len() as usize / skipped_samples_per_vblank * skipped_samples_per_vblank]
    samples
}

impl Audio {
    /// Access the global audio state.
    ///
    /// Note that this gets called during an interrupt *and* on the main thread. This makes it unsound - but we don't care!
    pub unsafe fn global() -> &'static mut Self {
        #[unsafe(link_section = ".iwram")]
        static AUDIO: GlobalState<Option<Audio>> = GlobalState::new(None);

        AUDIO.get_mut_unchecked().get_or_insert_with(|| Self {
            bufs: [[0; BUFFER_SIZE]; 2],
            buf_toggle: false,
            channels: [None; CHANNELS],
            playback_speed: F32::one(),
        })
    }

    #[inline]
    pub fn set_playback_speed(&mut self, playback_speed: F32) {
        self.playback_speed = playback_speed;
    }

    /// Sets the current background track sound.
    #[inline]
    pub fn set_bg(&mut self, id: Option<SoundId>) {
        self.channels[BG_CHANNEL] = id.map(|id| {
            let sound = load(id);
            let skip_rate = sound.freq / SAMPLE_RATE_HZ as i32;
            let samples = clip_to_vblank(skip_rate, &sound.samples);
            PlayingSound {
                sound_id: id,
                samples,
                is_looping: true,
                pos: F32::zero().conv(),
                len: F32::from_int(samples.len() as i32),
                skip_rate,
            }
        });
    }

    /// Cancel the sound effect, if it's running, before its natural end.
    #[inline]
    pub fn cancel_sfx(&mut self, id: SoundId) {
        self.channels[BG_CHANNEL + 1..].iter_mut().for_each(|c| {
            c.take_if(|c| c.sound_id == id);
        });
    }

    /// Play a sound effect, with optional looping.
    ///
    /// If `overwrite` is false, the sound will not be played if there is already a sound with the given ID playing.
    #[inline]
    pub fn play_sfx_ext(&mut self, id: SoundId, is_looping: bool, overwrite: bool) {
        if !overwrite {
            if self.channels[BG_CHANNEL + 1..]
                .iter()
                .flat_map(Option::as_ref)
                .any(|c| c.sound_id == id)
            {
                return;
            }
        }

        if let Some(c) = self.channels[BG_CHANNEL + 1..]
            .iter_mut()
            .find(|c| c.is_none())
        {
            let sound = load(id);
            let skip_rate = sound.freq / SAMPLE_RATE_HZ as i32;
            let samples = clip_to_vblank(skip_rate, &sound.samples);
            *c = Some(PlayingSound {
                sound_id: id,
                samples,
                is_looping,
                pos: F32::zero().conv(),
                len: F32::from_int(samples.len() as i32),
                skip_rate,
            });
        }
    }

    #[inline]
    pub fn play_sfx(&mut self, id: SoundId) {
        self.play_sfx_ext(id, false, true);
    }
}

/// Represents a sound that is current being played.
#[derive(Copy, Clone)]
struct PlayingSound {
    sound_id: SoundId,

    /// The audio samples that make up the sound.
    samples: &'static [i8],
    is_looping: bool,

    /// Records where we currently are in the sound's playback.
    ///
    /// This value is fractional because different sounds may have different playback speeds or sample rates.
    pos: F<i32, 4>,
    /// The length of the audio, in samples.
    len: F32,
    /// The playback rate of the audio relative to the sample rate. Effectively, this is how many samples get mixed per vblank.
    skip_rate: F32,
}

#[cfg(not(platform = "gba"))]
pub fn init() {
    // TODO
}

/// Set up the global audio state.
#[cfg(platform = "gba")]
pub fn init() {
    // Init audio data state
    let _ = unsafe { Audio::global() };

    // Enable sound and FIFO channel A
    SOUND_ENABLED.write(SoundEnable::new().with_enabled(true));
    SOUND_MIX.write(
        SoundMix::new()
            .with_sound_a_full(true)
            .with_sound_a_left(true)
            .with_sound_a_right(true)
            .with_sound_a_reset(true),
    );

    // Set up the timer such that a sample plays every time it overflows
    TIMER0_RELOAD.write((65536 - CYCLES_PER_SAMPLE) as u16);
    TIMER0_CONTROL.write(
        TimerControl::new()
            .with_scale(TimerScale::_1)
            .with_enabled(true),
    );
}

#[cfg(not(platform = "gba"))]
pub fn vblank_tick() {
    // TODO
}

/// Tick the audio state every vblank.
#[inline]
#[cfg(platform = "gba")]
pub fn vblank_tick() {
    let audio = unsafe { Audio::global() };

    // Set up the DMA hardware to copy to the DSP
    unsafe {
        // We use the GBA's built-in DMA hardware to automatically copy sound data to the DSP sample registers at the correct
        // time. This is the only viable and performant way of doing this. In theory we could write the data manually, but we'd
        // need to do this about 10,000 times per second, which simply is not viable from a performance standpoint.
        DMA1_CONTROL.write(DmaControl::new());
        DMA1_SRC.write(audio.bufs[audio.buf_toggle as usize].as_ptr() as _);
        DMA1_DEST.write(FIFO_A.as_mut_ptr() as _);
        // TODO: Should this be done?
        DMA1_COUNT.write(1);
        DMA1_CONTROL.write(
            DmaControl::new()
                .with_src_addr_control(SrcAddrControl::Increment)
                .with_dest_addr_control(DestAddrControl::Fixed)
                .with_repeat(true)
                .with_transfer_32bit(true)
                .with_start_time(DmaStartTime::Special)
                .with_enabled(true),
        );
    }
    // Switch buffers
    audio.buf_toggle ^= true;

    // Mix sounds into temporary sample buffer
    #[cfg_attr(platform = "gba", unsafe(link_section = ".iwram"))]
    static NEW_SAMPLES: GlobalState<[i16; BUFFER_SIZE]> = GlobalState::new([0; BUFFER_SIZE]);
    let new_samples = unsafe { NEW_SAMPLES.get_mut_unchecked() };
    new_samples.fill(0);

    for c in audio.channels.iter_mut() {
        if let Some(chan) = c {
            // Calculate the skip rate for the next vblank period for this sound
            let skip_rate = chan.skip_rate * audio.playback_speed;

            // Work out how many samples we need to mix from the source buffer
            let n = if chan.is_looping {
                // For sounds that loop, we need to modulo the sound position around to the front of the source buffer.
                // TODO: Assumes that looping sounds are always longer than a vblank in length
                // TODO: This is broken. If we get to the end of the sound, we should copy the end of the sound and the start
                if chan.pos.conv() + chan.skip_rate * SAMPLES_PER_VBLANK as i32 >= chan.len {
                    // chan.pos -= chan.len.conv()
                    chan.pos *= 0;
                }

                debug_assert!(
                    chan.samples.len() >= (skip_rate * SAMPLES_PER_VBLANK as i32).int() as usize,
                    "looping sound must be longer than a vblank"
                );
                // Handle edge-case where we get to the end of the sound
                if chan.pos.int() as usize + SAMPLES_PER_VBLANK as usize >= chan.samples.len() {
                    (SAMPLES_PER_VBLANK as usize).min(
                        (F32::from_int(chan.samples.len() as i32 - chan.pos.int()) / skip_rate)
                            .int() as usize,
                    )
                } else {
                    SAMPLES_PER_VBLANK as usize
                }
            } else {
                // If we've run out of samples, it's time for the sound to finish playing.
                if chan.pos.conv() >= chan.len {
                    *c = None;
                    continue;
                }
                // For sounds that do not loop, we limit the number of samples that get mixed in to avoid overflowing the source buffer.
                let samples_left = ((chan.len - chan.pos.conv()).max(F32::zero())
                    * skip_rate.recip())
                .int() as usize;

                // Stop the sound if there are no more samples to play
                if samples_left == 0 {
                    *c = None;
                    continue;
                } else {
                    samples_left.min(SAMPLES_PER_VBLANK as usize)
                }
            };

            // Actually mix the current sound into the temporary mixing buffer. This is the bit that needs to be *really fast*!
            for i in 0..n {
                unsafe {
                    *index_mut(new_samples, i) +=
                        *index(&chan.samples, chan.pos.int() as usize) as i16;
                }
                chan.pos += skip_rate.conv();
            }
        }
    }

    // Write temporary sample buffer to DSP buffers, clamping the samples
    audio.bufs[audio.buf_toggle as usize]
        .iter_mut()
        .zip(new_samples.iter_mut())
        .for_each(|(s, new)| *s = (*new).clamp(-127, 127) as i8);
}
