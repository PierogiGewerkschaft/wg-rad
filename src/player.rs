use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::fs;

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

impl PlayerList {
    pub fn load() -> Self {
        // Use v2 to avoid crashing from old JSON formats
        if let Ok(data) = fs::read_to_string("players_v2.json")
            && let Ok(list) = serde_json::from_str(&data)
        {
            return list;
        }
        Self {
            players: vec![
                Player {
                    name: "Player 1".into(),
                    is_active: true,
                },
                Player {
                    name: "Player 2".into(),
                    is_active: true,
                },
                Player {
                    name: "Player 3".into(),
                    is_active: true,
                },
            ],
        }
    }

    pub fn save(&self) {
        if let Ok(data) = serde_json::to_string_pretty(self) {
            let _ = fs::write("players_v2.json", data);
        }
    }
}
