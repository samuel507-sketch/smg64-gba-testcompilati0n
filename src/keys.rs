use super::*;

const KEY_COUNT: usize = 10;

#[derive(Copy, Clone)]
#[repr(u8)]
pub enum Key {
    A = 0,
    B = 1,
    Left = 2,
    Right = 3,
    Up = 4,
    Down = 5,
    L = 6,
    R = 7,
    Select = 8,
    Start = 9,
}

#[derive(Copy, Clone, Default)]
pub struct KeyState<T = bool> {
    pub state: [T; KEY_COUNT],
}

impl<T: Copy> KeyState<T> {
    pub const fn new(state: T) -> Self {
        Self {
            state: [state; KEY_COUNT],
        }
    }

    pub fn a(&self) -> T {
        self.state[Key::A as usize]
    }
    pub fn b(&self) -> T {
        self.state[Key::B as usize]
    }
    pub fn left(&self) -> T {
        self.state[Key::Left as usize]
    }
    pub fn right(&self) -> T {
        self.state[Key::Right as usize]
    }
    pub fn up(&self) -> T {
        self.state[Key::Up as usize]
    }
    pub fn down(&self) -> T {
        self.state[Key::Down as usize]
    }
    pub fn l(&self) -> T {
        self.state[Key::L as usize]
    }
    pub fn r(&self) -> T {
        self.state[Key::R as usize]
    }
    pub fn select(&self) -> T {
        self.state[Key::Select as usize]
    }
    pub fn start(&self) -> T {
        self.state[Key::Start as usize]
    }
}

#[derive(Copy, Clone, Default)]
pub struct KeyMgr {
    pub held: KeyState,
    pub pending: KeyState,
    pub pressed: KeyState,
    pub time: KeyState<Option<F32>>,
}

impl KeyMgr {
    pub fn held(&self) -> &KeyState {
        &self.held
    }
    pub fn pressed(&self) -> &KeyState {
        &self.pressed
    }

    pub fn take(&mut self, key: Key) -> bool {
        if self.held.state[key as usize] {
            self.held.state[key as usize] = false;
            self.pressed.state[key as usize] = false;
            true
        } else {
            false
        }
    }

    pub fn latch_held(&mut self, held: KeyState) {
        for i in 0..KEY_COUNT {
            self.pending.state[i] |= held.state[i];
        }
    }

    pub fn end_tick(&mut self, dt: F32, held: KeyState) {
        self.latch_held(held);

        for i in 0..self.held.state.len() {
            self.time.state[i] = if self.held.state[i] {
                Some(self.time.state[i].unwrap_or_default() + dt)
            } else {
                None
            };
            self.pressed.state[i] = !self.held.state[i] && self.pending.state[i];
        }
        self.held = self.pending;
        self.pending = KeyState::new(false);
    }
}
