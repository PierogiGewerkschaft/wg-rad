use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(PlayerList::load())
            .init_resource::<Winner>()
            .init_resource::<DebugSettings>()
            .init_resource::<SessionRoster>()
            .init_resource::<AllOrNothingPhase>();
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

/// Captures which players were selected when leaving the menu so players
/// eliminated in earlier rounds are not offered as non-previously selected teammates.
#[derive(Resource, Default, Debug, Clone)]
pub struct SessionRoster {
    pub initial_active: HashSet<String>,
}

impl SessionRoster {
    pub fn capture_from(&mut self, player_list: &PlayerList) {
        self.initial_active = player_list
            .players
            .iter()
            .filter(|player| player.is_active)
            .map(|player| player.name.clone())
            .collect();
    }

    pub fn clear(&mut self) {
        self.initial_active.clear();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AllOrNothingOutcome {
    /// Wheel landed on the winner's team -> original winner is the final winner.
    TeamSelected { landed_label: String },
    /// Wheel landed on a remaining player -> team is safe, this player is the 1st winner.
    RemainingPlayerSelected(Player),
}

#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub enum AllOrNothingPhase {
    #[default]
    Inactive,
    Picking {
        original_winner: Player,
        team_color: [u8; 3],
        required_picks: usize,
        selected_names: Vec<String>,
    },
    ActiveSpin {
        original_winner: Player,
        teammates: Vec<Player>,
        team_color: [u8; 3],
    },
    Result {
        original_winner: Player,
        teammates: Vec<Player>,
        team_color: [u8; 3],
        outcome: AllOrNothingOutcome,
    },
    /// Follow-up spin for the 2nd winner after the team escaped; hides Alles oder nichts.
    PendingSecondWinner { first_winner_name: String },
}

pub fn can_offer_all_or_nothing(remaining_active: usize) -> bool {
    remaining_active > 1
}

pub fn required_teammate_count(remaining_active: usize) -> usize {
    remaining_active.saturating_sub(1)
}

pub fn eligible_teammates<'a>(players: &'a [Player], roster: &SessionRoster) -> Vec<&'a Player> {
    players
        .iter()
        .filter(|player| !player.is_active && !roster.initial_active.contains(&player.name))
        .collect()
}

pub fn team_member_label(member: &Player, original_winner: &Player) -> String {
    if member.name == original_winner.name {
        member.name.clone()
    } else {
        format!("{} ({})", member.name, original_winner.name)
    }
}

pub fn team_joined_names(winner: &Player, teammates: &[Player]) -> String {
    std::iter::once(winner.name.as_str())
        .chain(teammates.iter().map(|player| player.name.as_str()))
        .collect::<Vec<_>>()
        .join(" + ")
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddPlayerError {
    Empty,
    Duplicate,
}

/// Names identify players everywhere (colors, slices, eliminations), so they must be unique.
/// Lists saved before that was enforced may hold duplicates: number them instead of dropping.
fn make_names_unique(players: &mut [Player]) {
    let mut taken: HashSet<String> = players.iter().map(|p| p.name.clone()).collect();
    let mut seen = HashSet::new();
    for player in players {
        if !seen.insert(player.name.clone()) {
            let unique = (2..)
                .map(|n| format!("{} ({n})", player.name))
                .find(|name| !taken.contains(name))
                .unwrap();
            taken.insert(unique.clone());
            seen.insert(unique.clone());
            player.name = unique;
        }
    }
}

impl PlayerList {
    /// Adds a player under the trimmed name, which is returned.
    pub fn add(&mut self, raw_name: &str, is_active: bool) -> Result<String, AddPlayerError> {
        let name = raw_name.trim();
        if name.is_empty() {
            return Err(AddPlayerError::Empty);
        }
        if self.players.iter().any(|p| p.name == name) {
            return Err(AddPlayerError::Duplicate);
        }
        self.players.push(Player {
            name: name.to_owned(),
            is_active,
        });
        Ok(name.to_owned())
    }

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
                    name: "Tobias".into(),
                    is_active: true,
                },
                Player {
                    name: "Vivan".into(),
                    is_active: true,
                },
                Player {
                    name: "Kilian".into(),
                    is_active: false,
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
        let mut list = Self::load_saved();
        make_names_unique(&mut list.players);
        list
    }

    fn load_saved() -> Self {
        // Try reading from browser LocalStorage on the web
        #[cfg(target_arch = "wasm32")]
        {
            if let Some(window) = web_sys::window()
                && let Ok(Some(storage)) = window.local_storage()
                && let Ok(Some(json)) = storage.get_item("glucksrad_players")
                && let Ok(players) = serde_json::from_str(&json)
            {
                return PlayerList { players };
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
            if let Some(window) = web_sys::window()
                && let Ok(Some(storage)) = window.local_storage()
            {
                let _ = storage.set_item("glucksrad_players", &json);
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
    use super::*;

    fn player(name: &str, is_active: bool) -> Player {
        Player {
            name: name.into(),
            is_active,
        }
    }

    #[test]
    fn zero_or_one_selected_player_does_not_spin() {
        assert_eq!(round_action(0), RoundAction::Menu);
        assert_eq!(round_action(1), RoundAction::Award);
        assert_eq!(round_action(2), RoundAction::Spin);
        assert_eq!(round_action(8), RoundAction::Spin);
    }

    #[test]
    fn add_trims_and_rejects_empty_and_duplicate_names() {
        let mut list = PlayerList {
            players: vec![player("Jonas", true)],
        };
        assert_eq!(list.add("  Corbi ", false), Ok("Corbi".to_string()));
        assert_eq!(list.add("   ", true), Err(AddPlayerError::Empty));
        assert_eq!(list.add(" Jonas ", true), Err(AddPlayerError::Duplicate));
        assert_eq!(
            list.players,
            vec![player("Jonas", true), player("Corbi", false)]
        );
    }

    #[test]
    fn saved_duplicates_are_numbered_without_losing_players() {
        let mut players = vec![
            player("Jonas", true),
            player("Jonas", false),
            player("Jonas (2)", true),
            player("Jonas", true),
        ];
        make_names_unique(&mut players);
        let names: Vec<&str> = players.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Jonas", "Jonas (3)", "Jonas (2)", "Jonas (4)"]);
    }

    #[test]
    fn all_or_nothing_requires_more_than_one_remaining_player() {
        assert!(!can_offer_all_or_nothing(0));
        assert!(!can_offer_all_or_nothing(1));
        assert!(can_offer_all_or_nothing(2));
        assert!(can_offer_all_or_nothing(5));
        assert_eq!(required_teammate_count(2), 1);
        assert_eq!(required_teammate_count(3), 2);
        assert_eq!(required_teammate_count(4), 3);
    }

    #[test]
    fn eligible_teammates_excludes_active_and_previously_selected_players() {
        let mut list = PlayerList {
            players: vec![
                player("Dorian", true),
                player("Jonas", true),
                player("Kilian", true),
                player("Adrian", false),
                player("Daniel", false),
            ],
        };
        let mut roster = SessionRoster::default();
        roster.capture_from(&list);
        // Simulate Dorian winning Round 1 and being deactivated.
        list.players[0].is_active = false;

        let eligible: Vec<&str> = eligible_teammates(&list.players, &roster)
            .into_iter()
            .map(|p| p.name.as_str())
            .collect();
        assert_eq!(eligible, vec!["Adrian", "Daniel"]);
    }

    #[test]
    fn team_member_label_formats_winner_and_picked_teammates() {
        let winner = player("Dorian", true);
        let picked = player("Adrian", false);
        assert_eq!(team_member_label(&winner, &winner), "Dorian");
        assert_eq!(team_member_label(&picked, &winner), "Adrian (Dorian)");
    }
}
