use super::*;

pub struct Menu {
    current_idx: usize,
    menu: usize,
}

const MENU_MAIN: usize = 0;
const MENU_OPTIONS: usize = 1;

impl Menu {
    pub fn new() -> Self {
        Self {
            current_idx: 0,
            menu: 0,
        }
    }

    pub fn update(
        &mut self,
        keys: &KeyMgr,
        scene: &mut Scene,
        config: &mut Config,
        ui: &mut Ui,
    ) -> bool {
        let main_items = [
            Text::from_args(format_args!("\x14   Resume")),
            Text::from_args(format_args!("\x13   Options")),
        ];
        let option_items = [
            Text::from_args(format_args!("\x14   Back")),
            if config.stage_textures {
                Text::from_args(format_args!("\x1E   Stage textures"))
            } else {
                Text::from_args(format_args!("\x1D   Stage textures"))
            },
            if config.figure_textures {
                Text::from_args(format_args!("\x1E   Figure textures"))
            } else {
                Text::from_args(format_args!("\x1D   Figure textures"))
            },
            if config.show_fps {
                Text::from_args(format_args!("\x1E \x1A FPS"))
            } else {
                Text::from_args(format_args!("\x1D \x1A FPS"))
            },
            if config.show_pos {
                Text::from_args(format_args!("\x1E \x15 Position"))
            } else {
                Text::from_args(format_args!("\x1D \x15 Position"))
            },
            if config.double_hres {
                Text::from_args(format_args!("\x1E \x16 Dual texturing"))
            } else {
                Text::from_args(format_args!("\x1D \x16 Dual texturing"))
            },
            Text::from_args(format_args!("  \x19 Resolution ({})", config.screen_height)),
            Text::from_args(format_args!("  \x18 Speed ({}x)", config.game_speed)),
            if let Some(vd) = config.view_distance {
                Text::from_args(format_args!("  \x17 View distance ({})", vd))
            } else {
                Text::from_args(format_args!("  \x17 View distance (uncapped)"))
            },
        ];

        let items: &[Text<32>] = match self.menu {
            MENU_MAIN => &main_items[..],
            MENU_OPTIONS => &option_items[..],
            _ => todo!(),
        };

        for (i, item) in items.iter().enumerate() {
            let pos = Vec2::new(16, 32 + i as i16 * 9);
            if i == self.current_idx {
                ui.add_element(UiElement {
                    pos,
                    tile: 0x1B,
                    size: ui::ElementSize::_8x8,
                });
            }
            for e in item.as_elements(pos + Vec2::new(16, 0)) {
                ui.add_element(e);
            }
        }

        if keys.pressed().up() {
            self.current_idx += items.len() - 1;
        }
        if keys.pressed().down() {
            self.current_idx += 1;
        }
        self.current_idx = self.current_idx % items.len();

        // Go back
        if keys.pressed().b() {
            match self.menu {
                MENU_MAIN => return false,
                MENU_OPTIONS => {
                    self.current_idx = 0;
                    self.menu = MENU_MAIN;
                }
                _ => unreachable!(),
            }
        }

        // Select entry
        if keys.pressed().a() {
            match (self.menu, self.current_idx) {
                (MENU_MAIN, 0) => return false,
                (MENU_MAIN, 1) => {
                    self.current_idx = 0;
                    self.menu = MENU_OPTIONS;
                }
                (MENU_OPTIONS, 0) => {
                    self.current_idx = 0;
                    self.menu = MENU_MAIN;
                }
                (MENU_OPTIONS, 1) => config.stage_textures ^= true,
                (MENU_OPTIONS, 2) => config.figure_textures ^= true,
                (MENU_OPTIONS, 3) => config.show_fps ^= true,
                (MENU_OPTIONS, 4) => config.show_pos ^= true,
                (MENU_OPTIONS, 5) => config.double_hres ^= true,
                (MENU_OPTIONS, 6) => {
                    if config.screen_height >= 160 {
                        config.screen_height = 80;
                    } else {
                        config.screen_height *= 2;
                    }
                }
                (MENU_OPTIONS, 7) => {
                    if config.game_speed <= 0.2 {
                        config.game_speed = 4.0;
                    } else {
                        config.game_speed *= 0.5;
                    }
                }
                (MENU_OPTIONS, 8) => {
                    config.view_distance = if let Some(vd) = config.view_distance {
                        if vd < 100 {
                            None
                        } else {
                            Some(vd * 2 / 3)
                        }
                    } else {
                        Some(512)
                    };
                }
                _ => unreachable!(),
            }
        }

        if DEBUG_TOOLS && keys.pressed().select() {
            if let Some(figure) = scene
                .entities
                .join(&mut scene.figure_store)
                .get(scene.player_id)
            {
                figure.model_id = match figure.model_id {
                    FigureModelId::Mario => FigureModelId::Larry,
                    FigureModelId::Larry => FigureModelId::Yoshi,
                    FigureModelId::Yoshi => FigureModelId::Wario,
                    FigureModelId::Wario => FigureModelId::Luigi,
                    _ => FigureModelId::Mario,
                };
            }
        }

        !keys.pressed().start()
    }
}
