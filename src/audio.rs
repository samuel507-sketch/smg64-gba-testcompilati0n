use super::*;

#[derive(Copy, Clone)]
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
    LarryHuh,
    LarryHooHoo,
    LarryHahaa,
    LarryYahahaha,
    MarioStepGrass,
    JoshHuh,
    JoshDum,
    JoshHippo,
    JoshHahn,
    WaggyYah,
    WaggyHey,
    WaggyHahawl,
    WaggyHwaah,
    WarloHau,
    WarloHuh,
    WarloWahaa,
    WarloWuaa,
}

#[derive(Debug)]
pub enum ActionSfx {
    Footstep,
    Jump(u8),
    LongJump,
    BackFlip,
    WallJump,
    Dive,
}

impl FigureModelId {
    pub fn map_action_sfx(&self, sfx: ActionSfx) -> Option<SoundId> {
        match (self, sfx) {
            // Mario
            (FigureModelId::Mario, ActionSfx::Footstep) => Some(SoundId::MarioStepGrass),
            (FigureModelId::Mario, ActionSfx::LongJump) => Some(SoundId::MarioYahoo),
            (FigureModelId::Mario, ActionSfx::BackFlip) => Some(SoundId::MarioWah),
            (FigureModelId::Mario, ActionSfx::Jump(0)) => Some(SoundId::MarioWah),
            (FigureModelId::Mario, ActionSfx::Jump(1)) => Some(SoundId::MarioYah),
            (FigureModelId::Mario, ActionSfx::Jump(_)) => Some(SoundId::MarioYahoo),
            (FigureModelId::Mario, ActionSfx::WallJump) => Some(SoundId::MarioWah),
            (FigureModelId::Mario, ActionSfx::Dive) => Some(SoundId::MarioHooHoo),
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
}

pub fn load(id: SoundId) -> Sound<'static> {
    #[repr(align(4))]
    struct Align<T>(T);

    match id {
        SoundId::BobBg => {
            static DATA: Align<[u8; 544280]> = Align(*include_bytes!("../processed/bob_bg.data"));
            bytemuck::from_bytes::<common::sounds::BobBg>(&DATA.0[..]).as_sound()
        }
        SoundId::CastleBg => {
            static DATA: Align<[u8; 474316]> =
                Align(*include_bytes!("../processed/castle_bg.data"));
            bytemuck::from_bytes::<common::sounds::CastleBg>(&DATA.0[..]).as_sound()
        }
        SoundId::DddBg => {
            static DATA: Align<[u8; 695500]> = Align(*include_bytes!("../processed/ddd_bg.data"));
            bytemuck::from_bytes::<common::sounds::DddBg>(&DATA.0[..]).as_sound()
        }
        SoundId::SnBg => {
            static DATA: Align<[u8; 672532]> = Align(*include_bytes!("../processed/sn_bg.data"));
            bytemuck::from_bytes::<common::sounds::SnBg>(&DATA.0[..]).as_sound()
        }
        SoundId::KrBg => {
            static DATA: Align<[u8; 427816]> = Align(*include_bytes!("../processed/kr_bg.data"));
            bytemuck::from_bytes::<common::sounds::KrBg>(&DATA.0[..]).as_sound()
        }
        SoundId::PssBg => {
            static DATA: Align<[u8; 567884]> = Align(*include_bytes!("../processed/pss_bg.data"));
            bytemuck::from_bytes::<common::sounds::PssBg>(&DATA.0[..]).as_sound()
        }
        SoundId::MarioYah => {
            static DATA: Align<[u8; 1964]> = Align(*include_bytes!("../processed/mario_yah.data"));
            bytemuck::from_bytes::<common::sounds::MarioYah>(&DATA.0[..]).as_sound()
        }
        SoundId::MarioWah => {
            static DATA: Align<[u8; 2396]> = Align(*include_bytes!("../processed/mario_wah.data"));
            bytemuck::from_bytes::<common::sounds::MarioWah>(&DATA.0[..]).as_sound()
        }
        SoundId::MarioYahoo => {
            static DATA: Align<[u8; 7580]> =
                Align(*include_bytes!("../processed/mario_yahoo.data"));
            bytemuck::from_bytes::<common::sounds::MarioYahoo>(&DATA.0[..]).as_sound()
        }
        SoundId::MarioHooHoo => {
            static DATA: Align<[u8; 4980]> =
                Align(*include_bytes!("../processed/mario_hoohoo.data"));
            bytemuck::from_bytes::<common::sounds::MarioHooHoo>(&DATA.0[..]).as_sound()
        }
        SoundId::LarryHuh => {
            static DATA: Align<[u8; 4020]> = Align(*include_bytes!("../processed/larry_huh.data"));
            bytemuck::from_bytes::<common::sounds::LarryHuh>(&DATA.0[..]).as_sound()
        }
        SoundId::LarryHooHoo => {
            static DATA: Align<[u8; 4580]> =
                Align(*include_bytes!("../processed/larry_hoohoo.data"));
            bytemuck::from_bytes::<common::sounds::LarryHooHoo>(&DATA.0[..]).as_sound()
        }
        SoundId::LarryHahaa => {
            static DATA: Align<[u8; 7904]> =
                Align(*include_bytes!("../processed/larry_hahaa.data"));
            bytemuck::from_bytes::<common::sounds::LarryHahaa>(&DATA.0[..]).as_sound()
        }
        SoundId::LarryYahahaha => {
            static DATA: Align<[u8; 9436]> =
                Align(*include_bytes!("../processed/larry_yahahaha.data"));
            bytemuck::from_bytes::<common::sounds::LarryYahahaha>(&DATA.0[..]).as_sound()
        }
        SoundId::MarioStepGrass => {
            static DATA: Align<[u8; 612]> =
                Align(*include_bytes!("../processed/mario_step_grass.data"));
            bytemuck::from_bytes::<common::sounds::MarioStepGrass>(&DATA.0[..]).as_sound()
        }

        //Josh
        SoundId::JoshHuh => {
            static DATA: Align<[u8; 2324]> = Align(*include_bytes!("../processed/josh_huh.data"));
            bytemuck::from_bytes::<common::sounds::JoshHuh>(&DATA.0[..]).as_sound()
        }
        SoundId::JoshDum => {
            static DATA: Align<[u8; 2092]> = Align(*include_bytes!("../processed/josh_dum.data"));
            bytemuck::from_bytes::<common::sounds::JoshDum>(&DATA.0[..]).as_sound()
        }
        SoundId::JoshHippo => {
            static DATA: Align<[u8; 6276]> = Align(*include_bytes!("../processed/josh_hippo.data"));
            bytemuck::from_bytes::<common::sounds::JoshHippo>(&DATA.0[..]).as_sound()
        }
        SoundId::JoshHahn => {
            static DATA: Align<[u8; 2556]> = Align(*include_bytes!("../processed/josh_hahn.data"));
            bytemuck::from_bytes::<common::sounds::JoshHahn>(&DATA.0[..]).as_sound()
        }

        //Waggy
        SoundId::WaggyYah => {
            static DATA: Align<[u8; 1804]> = Align(*include_bytes!("../processed/waggy_yah.data"));
            bytemuck::from_bytes::<common::sounds::WaggyYah>(&DATA.0[..]).as_sound()
        }
        SoundId::WaggyHey => {
            static DATA: Align<[u8; 3052]> = Align(*include_bytes!("../processed/waggy_hey.data"));
            bytemuck::from_bytes::<common::sounds::WaggyHey>(&DATA.0[..]).as_sound()
        }
        SoundId::WaggyHahawl => {
            static DATA: Align<[u8; 5180]> =
                Align(*include_bytes!("../processed/waggy_hahawl.data"));
            bytemuck::from_bytes::<common::sounds::WaggyHahawl>(&DATA.0[..]).as_sound()
        }
        SoundId::WaggyHwaah => {
            static DATA: Align<[u8; 3548]> =
                Align(*include_bytes!("../processed/waggy_hwaah.data"));
            bytemuck::from_bytes::<common::sounds::WaggyHwaah>(&DATA.0[..]).as_sound()
        }

        //Warlo
        SoundId::WarloHau => {
            static DATA: Align<[u8; 2156]> = Align(*include_bytes!("../processed/warlo_hau.data"));
            bytemuck::from_bytes::<common::sounds::WarloHau>(&DATA.0[..]).as_sound()
        }
        SoundId::WarloHuh => {
            static DATA: Align<[u8; 3668]> = Align(*include_bytes!("../processed/warlo_huh.data"));
            bytemuck::from_bytes::<common::sounds::WarloHuh>(&DATA.0[..]).as_sound()
        }
        SoundId::WarloWahaa => {
            static DATA: Align<[u8; 6996]> =
                Align(*include_bytes!("../processed/warlo_wahaa.data"));
            bytemuck::from_bytes::<common::sounds::WarloWahaa>(&DATA.0[..]).as_sound()
        }
        SoundId::WarloWuaa => {
            static DATA: Align<[u8; 6668]> = Align(*include_bytes!("../processed/warlo_wuaa.data"));
            bytemuck::from_bytes::<common::sounds::WarloWuaa>(&DATA.0[..]).as_sound()
        }
    }
}

const VBLANK_CYCLES: u32 = 280896;
const SAMPLE_RATE_HZ: u32 = 10512; // Chosen to line up with vblank with an integer buffer size of a multiple of 16
const BUFFER_SIZE: usize = (SAMPLE_RATE_HZ * VBLANK_CYCLES / (1 << 24) + 1) as usize;
const _: () = assert!(BUFFER_SIZE == 176);
const CLOCK_HZ: u32 = 1 << 24;
const CYCLES_PER_SAMPLE: u32 = CLOCK_HZ / SAMPLE_RATE_HZ;

const CHANNELS: usize = 4;
const BG_CHANNEL: usize = 0;

pub struct Audio {
    bufs: [[i8; BUFFER_SIZE]; 2],
    sample_idx: usize,
    buf_toggle: bool,
    channels: [Option<PlayingSound>; CHANNELS],
}

impl Audio {
    pub unsafe fn global() -> &'static mut Self {
        #[link_section = ".ewram"]
        static AUDIO: GlobalState<Option<Audio>> = GlobalState::new(None);

        AUDIO.get_mut_unchecked().get_or_insert_with(|| Self {
            bufs: [[0; BUFFER_SIZE]; 2],
            sample_idx: 0,
            buf_toggle: false,
            channels: [None; CHANNELS],
        })
    }

    pub fn set_bg(&mut self, id: Option<SoundId>) {
        self.channels[BG_CHANNEL] = id.map(|id| {
            let sound = load(id);
            PlayingSound {
                samples: &sound.samples,
                started_idx: self.sample_idx,
                ending_idx: None,
                skip_rate: sound.freq / Fp::from_i32(SAMPLE_RATE_HZ as i32),
            }
        });
    }

    pub fn play_sfx(&mut self, id: SoundId) {
        let sound = load(id);
        if let Some(c) = self.channels[BG_CHANNEL + 1..]
            .iter_mut()
            .find(|c| c.is_none())
        {
            *c = Some(PlayingSound {
                samples: &sound.samples,
                started_idx: self.sample_idx,
                ending_idx: Some(
                    self.sample_idx
                        + sound.samples.len() * SAMPLE_RATE_HZ as usize / sound.freq.int() as usize,
                ),
                skip_rate: sound.freq / Fp::from_i32(SAMPLE_RATE_HZ as i32),
            });
        }
    }
}

#[derive(Copy, Clone)]
struct PlayingSound {
    samples: &'static [i8],
    started_idx: usize,
    ending_idx: Option<usize>,
    skip_rate: Fp,
}

pub fn init() {
    // Enable sound and FIFO channel A

    SOUND_ENABLED.write(SoundEnable::new().with_enabled(true));
    SOUND_MIX.write(
        SoundMix::new()
            .with_sound_a_full(true)
            .with_sound_a_left(true)
            .with_sound_a_right(true)
            .with_sound_a_reset(true),
    );

    let audio = unsafe { Audio::global() };

    // Set up automatic streaming of audio to FIFO via DMA

    TIMER0_RELOAD.write((65536 - CYCLES_PER_SAMPLE) as u16);
    TIMER0_CONTROL.write(
        TimerControl::new()
            .with_scale(TimerScale::_1)
            .with_enabled(true),
    );
}

#[link_section = ".fast_text"]
#[inline(never)]
pub fn vblank_tick() {
    let audio = unsafe { Audio::global() };

    // Switch buffers
    unsafe {
        DMA1_CONTROL.write(DmaControl::new());
        DMA1_SRC.write(audio.bufs[audio.buf_toggle as usize].as_ptr() as _);
        DMA1_DEST.write(FIFO_A.as_mut_ptr() as _);
        // TODO: Should this be done?
        // DMA1_COUNT.write(8);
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
    audio.buf_toggle ^= true;

    // Mix sounds into temporary sample buffer
    #[link_section = ".ewram"]
    static NEW_SAMPLES: GlobalState<[i16; BUFFER_SIZE]> = GlobalState::new([0; BUFFER_SIZE]);
    let new_samples = unsafe { NEW_SAMPLES.get_mut_unchecked() };
    new_samples.fill(0);

    for chan in audio.channels.iter().filter_map(|c| c.as_ref()) {
        let mut sound_pos =
            Fp::<4>::from_i32((audio.sample_idx - chan.started_idx) as i32) * chan.skip_rate.conv();

        // Work out how many samples we need to mix from the source buffer
        let n = if chan.ending_idx.is_some() {
            // For sounds that do not loop, we limit the number of samples that get mixed in to avoid overflowing the source buffer.
            (chan.samples.len().saturating_sub(sound_pos.int() as usize) as usize).min(BUFFER_SIZE)
        } else {
            // For sounds that loop, we need to modulo the sound position around to the front of the source buffer.
            // TODO: Find a faster way of doing this, perhaps resetting the sound start time?
            // TODO: Fix issue where looping over the end needs to happen in two steps
            sound_pos = sound_pos % (chan.skip_rate.conv() * chan.samples.len() as i32);

            debug_assert!(
                chan.samples.len() >= (chan.skip_rate * BUFFER_SIZE as i32).int() as usize,
                "looping sound must be longer than a vblank"
            );
            BUFFER_SIZE
        };

        for i in 0..n {
            unsafe {
                *new_samples.get_unchecked_mut(i) +=
                    *index(&chan.samples, sound_pos.int() as usize) as i16;
            }
            sound_pos += chan.skip_rate.conv();
        }
    }

    // Write temporary sample buffer to FIFO buffers, clamping the samples
    audio.bufs[audio.buf_toggle as usize]
        .iter_mut()
        .zip(new_samples.iter_mut())
        .for_each(|(s, new)| *s = (*new).clamp(-127, 127) as i8);

    // Stop finished sounds
    for chan in &mut audio.channels {
        if let Some(c) = chan {
            if let Some(ending_idx) = c.ending_idx
                && audio.sample_idx > ending_idx
            {
                *chan = None;
            }
        }
    }

    audio.sample_idx += BUFFER_SIZE;
}
