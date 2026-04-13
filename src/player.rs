use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::fs;

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(PlayerList::load())
            .insert_resource(Winner::default());
    }
}

// Predefined high-contrast palette (Crimson, Azure, Amber, Emerald, Amethyst)
pub const PALETTE: [[f32; 3]; 5] = [
    [0.9, 0.15, 0.3],
    [0.15, 0.6, 0.9],
    [0.95, 0.75, 0.1],
    [0.15, 0.8, 0.4],
    [0.6, 0.25, 0.8],
];

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Player {
    pub name: String,
    pub is_active: bool,
    pub color_rgb: [f32; 3],
}

#[derive(Resource, Serialize, Deserialize)]
pub struct PlayerList {
    pub players: Vec<Player>,
}

#[derive(Resource, Default)]
pub struct Winner(pub Option<Player>);

impl PlayerList {
    pub fn load() -> Self {
        if let Ok(data) = fs::read_to_string("players.json")
            && let Ok(list) = serde_json::from_str(&data)
        {
            return list;
        }

        Self {
            players: vec![
                Player {
                    name: "Player 1".into(),
                    is_active: true,
                    color_rgb: PALETTE[0],
                },
                Player {
                    name: "Player 2".into(),
                    is_active: true,
                    color_rgb: PALETTE[1],
                },
            ],
        }
    }

    pub fn save(&self) {
        if let Ok(data) = serde_json::to_string_pretty(self) {
            let _ = fs::write("players.json", data);
        }
    }
}
