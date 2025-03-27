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
    const fn new(state: T) -> Self {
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
}

static mut KEY_MGR: KeyMgr = KeyMgr {
    pending: KeyState::new(false),

    held: KeyState::new(false),
    pressed: KeyState::new(false),
    time: KeyState::new(None),
};

#[inline]
pub fn get() -> KeyMgr {
    // Is this safe? Is this even sound? Is this *ever* sound? Hell no!
    unsafe { KEY_MGR }
}

#[cfg(not(platform = "gba"))]
pub fn read_state() {
    // TODO
}

#[inline]
#[cfg(platform = "gba")]
pub fn read_state() {
    let keys = KEYINPUT.read();
    let held = [
        keys.a(),
        keys.b(),
        keys.left(),
        keys.right(),
        keys.up(),
        keys.down(),
        keys.l(),
        keys.r(),
        keys.select(),
        keys.start(),
    ];
    // SAFETY: This isn't safe
    unsafe {
        for i in 0..KEY_COUNT {
            KEY_MGR.pending.state[i] |= held[i];
        }
    }
}

#[inline]
pub fn irq() {
    read_state();
}

#[inline]
pub fn end_tick(dt: F32) {
    read_state();
    // SAFETY: What safety?
    unsafe {
        for i in 0..KEY_COUNT {
            KEY_MGR.time.state[i] = if KEY_MGR.held.state[i] {
                Some(KEY_MGR.time.state[i].unwrap_or_default() + dt)
            } else {
                None
            };
            KEY_MGR.pressed.state[i] = !KEY_MGR.held.state[i] && KEY_MGR.pending.state[i];
        }
        KEY_MGR.held = KEY_MGR.pending;
        KEY_MGR.pending = KeyState::new(false);
    }
}
