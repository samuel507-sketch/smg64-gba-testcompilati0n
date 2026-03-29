use super::*;

/// Represents the game's configuration state.
pub struct Config {
    pub textures: bool,
    pub show_fps: bool,
    pub show_pos: bool,
    pub double_hres: bool,
    pub screen_height: usize,
    pub game_speed: f32,
    pub view_distance: Option<F32>, // proportion of whole VD
}
