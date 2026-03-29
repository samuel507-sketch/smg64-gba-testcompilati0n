use super::*;

/// Represents the pause menu state.
pub struct Menu {
    current_idx: usize,
    menu: usize,
}

// The IDs of the different pause menus
const MENU_MAIN: usize = 0;
const MENU_OPTIONS: usize = 1;

impl Menu {
    pub fn new() -> Self {
        Self {
            current_idx: 0,
            menu: 0,
        }
    }

    /// Update menu state according to the current frame's input
    pub fn update<E: Env>(
        &mut self,
        keys: &KeyMgr,
        scene: &mut Scene,
        config: &mut Config,
        ui: &mut Ui,
    ) -> bool {
        // Items on the main menu
        let main_items = [
            Text::from_args(format_args!("\x14   Resume")),
            Text::from_args(format_args!("\x13   Options")),
        ];

        // Items on the options menu
        let option_items = [
            Text::from_args(format_args!("\x14   Back")),
            if config.textures {
                Text::from_args(format_args!("\x1E   Textures"))
            } else {
                Text::from_args(format_args!("\x1D   Textures"))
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
                Text::from_args(format_args!(
                    "  \x17 View distance ({:.0}%)",
                    vd.to_f32() * 100.0
                ))
            } else {
                Text::from_args(format_args!("  \x17 View distance (uncapped)"))
            },
        ];

        // Choose which menu to render based on the current menu ID
        let items: &[Text<32>] = match self.menu {
            MENU_MAIN => &main_items[..],
            MENU_OPTIONS => &option_items[..],
            _ => todo!(),
        };

        // Add UI elements for each menu item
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

        // Menu navigation
        if keys.pressed().up() {
            self.current_idx += items.len() - 1;
            unsafe { Audio::global().play_sfx(SoundId::MenuChange) };
        }
        if keys.pressed().down() {
            self.current_idx += 1;
            unsafe { Audio::global().play_sfx(SoundId::MenuChange) };
        }
        self.current_idx = self.current_idx % items.len();

        // Go back
        if keys.pressed().b() {
            match self.menu {
                MENU_MAIN => return false,
                MENU_OPTIONS => {
                    self.current_idx = 0;
                    self.menu = MENU_MAIN;
                    unsafe { Audio::global().play_sfx(SoundId::MenuChange) };
                }
                _ => unreachable!(),
            }
        }

        // Select menu item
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
                (MENU_OPTIONS, 1) => config.textures ^= true,
                (MENU_OPTIONS, 2) => config.show_fps ^= true,
                (MENU_OPTIONS, 3) => config.show_pos ^= true,
                (MENU_OPTIONS, 4) => config.double_hres ^= true,
                (MENU_OPTIONS, 5) => {
                    let heights = E::screen_heights();

                    // Find the next vertical screen resolution
                    let next_idx = heights
                        .iter()
                        .enumerate()
                        .find(|(_, h)| **h == config.screen_height)
                        .map(|(idx, _)| (idx + 1) % heights.len())
                        .unwrap_or(0);
                    config.screen_height = heights[next_idx];
                }
                (MENU_OPTIONS, 6) => {
                    if config.game_speed <= 0.2 {
                        config.game_speed = 4.0;
                    } else {
                        config.game_speed *= 0.5;
                    }
                }
                (MENU_OPTIONS, 7) => {
                    config.view_distance = if let Some(vd) = config.view_distance {
                        if vd <= F32::from_f32(0.2) {
                            None
                        } else {
                            Some(vd - F32::from_f32(0.1))
                        }
                    } else {
                        Some(F32::one())
                    };
                }
                _ => unreachable!(),
            }
            unsafe { Audio::global().play_sfx(SoundId::MenuChange) };
        }

        if DEBUG_TOOLS {
            // If select is pressed on the pause menu, swap the character model
            if keys.pressed().select() {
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
                    unsafe { Audio::global().play_sfx(SoundId::MenuChange) };
                }
            }

            // If L or R are pressed on the pause menu, skip to a different stage
            let stages = [
                StageId::Castle,
                StageId::CastleInterior,
                StageId::CastleBasement,
                StageId::CastleCourtyard,
                StageId::BobombBattlefield,
                StageId::WhompsFortress,
                StageId::CoolCoolMountain,
                StageId::JollyRogerBay,
                StageId::BowserInTheDarkWorld,
                StageId::PeachsSlide,
                StageId::TallTallMountain,
                StageId::TickTockClock,
            ];
            if keys.pressed().r() {
                scene.change(
                    *stages
                        .iter()
                        .cycle()
                        .skip_while(|s| **s != scene.stage_id)
                        .nth(1)
                        .unwrap(),
                );
                unsafe { Audio::global().play_sfx(SoundId::MenuChange) };
            } else if keys.pressed().l() {
                scene.change(
                    *stages
                        .iter()
                        .rev()
                        .cycle()
                        .skip_while(|s| **s != scene.stage_id)
                        .nth(1)
                        .unwrap(),
                );
                unsafe { Audio::global().play_sfx(SoundId::MenuChange) };
            }
        }

        // If start is pressed, close the menu
        !keys.pressed().start()
    }
}
