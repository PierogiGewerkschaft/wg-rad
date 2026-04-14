use bevy::prelude::*;

#[derive(States, Debug, Clone, Copy, Eq, PartialEq, Hash, Default)]
pub enum AppState {
    #[default]
    Menu,
    IdleNormal,
    IdleParty,
    SpinningNormal,
    SpinningParty,
    ResultNormal,
    ResultParty,
}
