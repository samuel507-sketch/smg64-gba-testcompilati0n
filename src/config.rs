use super::*;

pub struct Config {
    pub stage_textures: bool,
    pub figure_textures: bool,
    pub show_fps: bool,
    pub show_pos: bool,
    pub double_hres: bool,
    pub screen_height: usize,
    pub game_speed: f32,
    pub view_distance: Option<i32>,
    pub player_model: FigureModelId,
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
            game_speed: 1.0,
            view_distance: None,
            player_model: FigureModelId::Mario,
        }
    }
}
