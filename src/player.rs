use bevy::prelude::*;
use serde::{Serialize, Deserialize};
use std::fs;

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(PlayerList::load())
           .insert_resource(Winner::default());
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Player {
    pub name: String,
    pub is_active: bool,
    pub color_seed: f32, // Used to generate a consistent color
}

#[derive(Resource, Serialize, Deserialize)]
pub struct PlayerList {
    pub players: Vec<Player>,
}

#[derive(Resource, Default)]
pub struct Winner(pub Option<String>);

impl PlayerList {
    pub fn load() -> Self {
        if let Ok(data) = fs::read_to_string("players.json") {
            if let Ok(list) = serde_json::from_str(&data) {
                return list;
            }
        }
        // Default data if file is missing
        Self {
            players: vec![
                Player { name: "Alice".into(), is_active: true, color_seed: 0.1 },
                Player { name: "Bob".into(), is_active: true, color_seed: 0.4 },
                Player { name: "Charlie".into(), is_active: true, color_seed: 0.7 },
            ]
        }
    }

    pub fn save(&self) {
        let data = serde_json::to_string_pretty(self).unwrap();
        fs::write("players.json", data).unwrap();
    }
}
