use super::*;

pub struct Config {
    pub stage_textures: bool,
    pub figure_textures: bool,
    pub show_fps: bool,
    pub show_pos: bool,
    pub double_hres: bool,
    pub screen_height: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            stage_textures: true,
            figure_textures: true,
            show_fps: false,
            show_pos: false,
            double_hres: false,
            screen_height: 80,
        }
    }
}
