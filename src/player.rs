use bevy::prelude::*;
use serde::{Deserialize, Serialize};

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(PlayerList::load())
            .init_resource::<Winner>()
            .init_resource::<DebugSettings>();
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Player {
    pub name: String,
    pub is_active: bool,
}

#[derive(Resource, Serialize, Deserialize)]
pub struct PlayerList {
    pub players: Vec<Player>,
}

#[derive(Resource, Default)]
pub struct Winner {
    pub player: Option<Player>,
    pub spin_color: [u8; 3], // Captures the dynamic color for the result screen
}

#[derive(Resource, Default)]
pub struct DebugSettings {
    pub enabled: bool,
}

/// What a round should do for this many checked players.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundAction {
    /// Nobody is selected, so the round cannot start.
    Menu,
    /// One player is selected, so they win without a spin.
    Award,
    Spin,
}

pub fn round_action(active_players: usize) -> RoundAction {
    match active_players {
        0 => RoundAction::Menu,
        1 => RoundAction::Award,
        _ => RoundAction::Spin,
    }
}

impl PlayerList {
    fn default_players() -> Self {
        Self {
            players: vec![
                Player {
                    name: "Dorian".into(),
                    is_active: true,
                },
                Player {
                    name: "Jonas".into(),
                    is_active: true,
                },
                Player {
                    name: "Kilian".into(),
                    is_active: true,
                },
                Player {
                    name: "Tobias".into(),
                    is_active: true,
                },
                Player {
                    name: "Adrian".into(),
                    is_active: false,
                },
                Player {
                    name: "Daniel".into(),
                    is_active: false,
                },
                Player {
                    name: "Mathias".into(),
                    is_active: false,
                },
                Player {
                    name: "Corbi".into(),
                    is_active: false,
                },
            ],
        }
    }
    pub fn load() -> Self {
        // Try reading from browser LocalStorage on the web
        #[cfg(target_arch = "wasm32")]
        {
            if let Some(window) = web_sys::window() {
                if let Ok(Some(storage)) = window.local_storage() {
                    if let Ok(Some(json)) = storage.get_item("glucksrad_players") {
                        if let Ok(players) = serde_json::from_str(&json) {
                            return PlayerList { players };
                        }
                    }
                }
            }
            Self::default_players()
        }

        // Try reading from file on PC/Mac
        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Ok(json) = std::fs::read_to_string("players.json")
                && let Ok(players) = serde_json::from_str(&json)
            {
                return PlayerList { players };
            }
            Self::default_players()
        }
    }
    pub fn save(&self) {
        let json = serde_json::to_string(&self.players).unwrap_or_default();

        // Use browser LocalStorage on the web
        #[cfg(target_arch = "wasm32")]
        {
            if let Some(window) = web_sys::window() {
                if let Ok(Some(storage)) = window.local_storage() {
                    let _ = storage.set_item("glucksrad_players", &json);
                }
            }
        }

        // Keep using standard files on PC/Mac
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = std::fs::write("players.json", json);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{RoundAction, round_action};

    #[test]
    fn zero_or_one_selected_player_does_not_spin() {
        assert_eq!(round_action(0), RoundAction::Menu);
        assert_eq!(round_action(1), RoundAction::Award);
        assert_eq!(round_action(2), RoundAction::Spin);
        assert_eq!(round_action(8), RoundAction::Spin);
    }
}
