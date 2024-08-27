use super::*;

pub struct Menu {
    current_idx: usize,
    menu: usize,
}

const ITEMS: usize = 2;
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
        keys_change: KeyInput,
        scene: &mut Scene,
        config: &mut Config,
        ui: &mut Ui,
    ) -> bool {
        let main_items = [
            Text::<24>::from_args(format_args!("Resume")),
            Text::<24>::from_args(format_args!("Options")),
        ];
        let option_items = [
            Text::<24>::from_args(format_args!("Back")),
            if config.stage_textures {
                Text::<24>::from_args(format_args!("\x1E Stage textures"))
            } else {
                Text::<24>::from_args(format_args!("\x1D Stage textures"))
            },
            if config.figure_textures {
                Text::<24>::from_args(format_args!("\x1E Figure textures"))
            } else {
                Text::<24>::from_args(format_args!("\x1D Figure textures"))
            },
            if config.show_fps {
                Text::<24>::from_args(format_args!("\x1E FPS"))
            } else {
                Text::<24>::from_args(format_args!("\x1D FPS"))
            },
            if config.show_pos {
                Text::<24>::from_args(format_args!("\x1E Position"))
            } else {
                Text::<24>::from_args(format_args!("\x1D Position"))
            },
            if config.double_hres {
                Text::<24>::from_args(format_args!("\x1E Dual texturing"))
            } else {
                Text::<24>::from_args(format_args!("\x1D Dual texturing"))
            },
            Text::<24>::from_args(format_args!("Resolution ({})", config.screen_height)),
            Text::<24>::from_args(format_args!("Speed ({}x)", config.game_speed)),
            if let Some(vd) = config.view_distance {
                Text::<24>::from_args(format_args!("View distance ({})", vd))
            } else {
                Text::<24>::from_args(format_args!("View distance (uncapped)"))
            },
        ];

        let items = match self.menu {
            MENU_MAIN => &main_items[..],
            MENU_OPTIONS => &option_items[..],
            _ => todo!(),
        };

        for (i, item) in items.iter().enumerate() {
            let pos = Vec2::new(16, 32 + i as i16 * 9);
            if i == self.current_idx {
                ui.add_element(UiElement {
                    pos,
                    tile: b'>',
                    size: ui::ElementSize::_8x8,
                });
            }
            for e in item.as_elements(pos + Vec2::new(16, 0)) {
                ui.add_element(e);
            }
        }

        if keys_change.up() {
            self.current_idx += items.len() - 1;
        }
        if keys_change.down() {
            self.current_idx += 1;
        }
        self.current_idx = self.current_idx % items.len();

        // Go back
        if keys_change.b() {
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
        if keys_change.a() {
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
                        if vd < 8 {
                            None
                        } else {
                            Some(vd * 2 / 3)
                        }
                    } else {
                        Some(48)
                    };
                }
                _ => unreachable!(),
            }
        }

        if keys_change.select() {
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

        !keys_change.start()
    }
}
