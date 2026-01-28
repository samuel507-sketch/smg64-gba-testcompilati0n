#![feature(generic_const_exprs)]

use crossterm::{
    event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    style::Color,
};
use math::F32;
use sm64_gba::{
    draw::Fb,
    keys::{Key, KeyMgr, KeyState},
    Env as _,
};
use std::{
    io::{self, Error, Write},
    panic, thread,
    time::{Duration, Instant},
};

pub struct Env;
impl sm64_gba::Env for Env {
    const W: usize = 120;
    const H: usize = 60;
    const STRIDE: usize = Self::W;
    const ROWS: usize = Self::H;
    const MAX_WARP: f32 = 0.3;
    fn screen_heights() -> &'static [usize] {
        &[Self::H]
    }
}

fn main() {
    let mut game = sm64_gba::Game::<Env>::init();

    let mut vram = vec![0u16; Env::W * Env::H * 2];
    let vram = &mut vram[Env::W * Env::H / 4..][..Env::W * Env::H];

    let fps = 20;

    let mut keys = KeyMgr::default();

    let mut key_state = KeyState::default();

    let mut last_keypress = Instant::now();

    let msg = screen(|stdout| {
        'game: loop {
            if last_keypress.elapsed() > Duration::from_secs(120) {
                break Ok(format!("Session ended due to lack of activity"));
            }

            let before = Instant::now();
    
            let palette = sm64_gba::draw::CURRENT_PALETTE.lock().unwrap().map(|col| {
                Color::Rgb {
                    r: (((col >> 0) & 0b11111) << 3) as u8,
                    g: (((col >> 5) & 0b11111) << 3) as u8,
                    b: (((col >> 10) & 0b11111) << 3) as u8,
                }
            });
            
            while event::poll(Duration::ZERO).unwrap() {
                let ev = event::read().unwrap();
                
                if let Event::Key(KeyEvent { code: KeyCode::Esc | KeyCode::Char('q'), .. }) = &ev {
                    break 'game Ok(format!("Thanks for playing!"));
                }
                
                let mut update = |kind, key| match kind {
                    KeyEventKind::Press => key_state.state[key as usize] = true,
                    KeyEventKind::Release => key_state.state[key as usize] = false,
                    _ => {},
                };
                
                if let Event::Key(KeyEvent { code, modifiers: KeyModifiers::NONE, kind, .. }) = ev {
                    last_keypress = Instant::now();
                    match code {
                        KeyCode::Left => update(kind, Key::Left),
                        KeyCode::Right => update(kind, Key::Right),
                        KeyCode::Up => update(kind, Key::Up),
                        KeyCode::Down => update(kind, Key::Down),
                        KeyCode::Char('x') => update(kind, Key::A),
                        KeyCode::Char('z') => update(kind, Key::B),
                        KeyCode::Char('a') => update(kind, Key::L),
                        KeyCode::Char('s') => update(kind, Key::R),
                        KeyCode::Backspace => update(kind, Key::Select),
                        KeyCode::Char('\r') => update(kind, Key::Start),
                        _ => {},
                    }
                }
            }
            
            keys.latch_held(key_state);
    
            // Execute the next game frame
            let fb = Fb::new(vram.as_mut_ptr(), &game.config);
            let dt = F32::from_f32(1.0 / fps as f32);
            game.next_frame(fb, keys, dt, None);
    
            keys.end_tick(dt, key_state);
            
            stdout.sync_update(|stdout| {
                let mut fg = Color::Reset;
                let mut bg = Color::Reset;
                stdout
                    .queue(style::SetForegroundColor(fg))
                    .unwrap()
                    .queue(style::SetBackgroundColor(bg))
                    .unwrap()
                    .queue(cursor::Hide)
                    .unwrap();
                    
                for y in (0..Env::H).step_by(2) {
                    stdout
                        .queue(cursor::MoveTo(0, y as u16 / 2))
                        .unwrap();
                    
                    for x in 0..Env::W {
                        let col0 = palette[vram[y * Env::W + x] as u8 as usize];
                        let col1 = palette[vram[(y + 1) * Env::W + x] as u8 as usize];
                        if col0 != col1 && fg != col0 {
                            fg = col0;
                            stdout.queue(style::SetForegroundColor(col0)).unwrap();
                        }
                        if bg != col1 {
                            bg = col1;
                            stdout.queue(style::SetBackgroundColor(col1)).unwrap();
                        }
                        stdout
                            .queue(style::Print(if col0 == col1 { ' ' } else { '🬂' }))
                            .unwrap();
                    }
                }
                
                stdout
                    .queue(cursor::MoveTo(0, Env::H as u16 / 2))
                    .unwrap()
                    .queue(style::SetForegroundColor(Color::White))
                    .unwrap()
                    .queue(style::SetBackgroundColor(Color::Reset))
                    .unwrap()
                    .queue(style::Print("q = Exit, Arrow keys = D-Pad, X = A, Z = B, A = L, S = R, Backspace = Select"))
                    .unwrap()
                    .queue(cursor::MoveTo(0, Env::H as u16 / 2 + 1))
                    .unwrap()
                    .queue(style::Print("Your terminal emulator should support the Kitty keyboard protocol"))
                    .unwrap();
            })
                .unwrap();
            stdout.flush().unwrap();
            
            // crossterm::cursor::position().unwrap();
    
            thread::sleep(Duration::from_millis(1000 / fps).saturating_sub(before.elapsed()));
        }
    })
        .unwrap();
    println!("{msg}");
}

use crossterm::{
    cursor, event, style, terminal, ExecutableCommand, QueueableCommand, SynchronizedUpdate,
};

fn screen<T>(
    f: impl FnOnce(&mut io::StdoutLock) -> Result<T, Error>, /* + panic::UnwindSafe*/
) -> Result<T, Error> {
    let mut stdout = io::stdout().lock();

    let _ = terminal::enable_raw_mode();
    let _ = stdout.execute(terminal::EnterAlternateScreen);
    let _ = stdout.execute(terminal::DisableLineWrap);
    let _ = stdout.execute(event::PushKeyboardEnhancementFlags(
        event::KeyboardEnhancementFlags::all(),
    ));

    let hook = panic::take_hook();
    panic::set_hook(Box::new(move |panic| {
        let mut stdout = io::stdout().lock();
        let _ = terminal::disable_raw_mode();
        let _ = stdout.execute(terminal::LeaveAlternateScreen);
        let _ = stdout.execute(terminal::EnableLineWrap);
        let _ = stdout.execute(cursor::Show);
        let _ = stdout.execute(event::PopKeyboardEnhancementFlags);
        hook(panic);
    }));
    let res = f(&mut stdout);

    let _ = terminal::disable_raw_mode();
    let _ = stdout.execute(terminal::LeaveAlternateScreen);
    let _ = stdout.execute(terminal::EnableLineWrap);
    let _ = stdout.execute(cursor::Show);
    let _ = stdout.execute(event::PopKeyboardEnhancementFlags);

    res
}
