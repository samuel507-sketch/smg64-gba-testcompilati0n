use super::*;

#[derive(Copy, Clone)]
pub enum SoundId {
    BobBg,
}

pub fn load(id: SoundId) -> Sound<'static> {
    #[repr(align(4))]
    struct Align<T>(T);

    match id {
        SoundId::BobBg => {
            static DATA: Align<[u8; 544280]> =
                Align(*include_bytes!("../processed/sound_background.data"));
            bytemuck::from_bytes::<common::sounds::BobBg>(&DATA.0[..]).as_sound()
        }
    }
}

const VBLANK_CYCLES: u32 = 280896;
const SAMPLE_RATE_HZ: u32 = 10512; // Chosen to line up with vblank with an integer buffer size of a multiple of 16
const BUFFER_SIZE: usize = 176;
const CLOCK_HZ: u32 = 1 << 24;
const CYCLES_PER_SAMPLE: u32 = CLOCK_HZ / SAMPLE_RATE_HZ;

struct Audio {
    bufs: [[i8; BUFFER_SIZE]; 2],
    sample_idx: usize,
    buf_toggle: bool,
    playing_sound: SoundId,
}

impl Audio {
    pub unsafe fn global() -> &'static mut Self {
        #[link_section = ".ewram"]
        static AUDIO: GlobalState<Option<Audio>> = GlobalState::new(None);

        AUDIO.get_mut_unchecked().get_or_insert_with(|| Self {
            bufs: [[0; BUFFER_SIZE]; 2],
            sample_idx: 0,
            buf_toggle: false,
            playing_sound: SoundId::BobBg,
        })
    }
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

    let bg = load(SoundId::BobBg);

    // Set up automatic streaming of audio to FIFO via DMA

    TIMER0_RELOAD.write((65536 - CYCLES_PER_SAMPLE) as u16);
    TIMER0_CONTROL.write(
        TimerControl::new()
            .with_scale(TimerScale::_1)
            .with_enabled(true),
    );
}

pub fn vblank_tick() {
    let audio = unsafe { Audio::global() };
    let sound = load(audio.playing_sound);

    // Switch buffers
    unsafe {
        DMA1_CONTROL.write(DmaControl::new());
        DMA1_SRC.write(audio.bufs[audio.buf_toggle as usize].as_ptr() as _);
        DMA1_DEST.write(FIFO_A.as_mut_ptr() as _);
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

    let skip_rate = sound.freq / Fp::from_i32(SAMPLE_RATE_HZ as i32);
    for (i, s) in audio.bufs[audio.buf_toggle as usize].iter_mut().enumerate() {
        *s = sound.samples[(Fp::<4>::from_i32((audio.sample_idx + i) as i32) * skip_rate.conv())
            .int() as usize
            % sound.samples.len()];
    }
    audio.sample_idx += BUFFER_SIZE;
}
