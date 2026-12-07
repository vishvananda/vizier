//! Owned clash facts; placement answers remain uncommitted until both are given.

use vizier_core::{ObjectId, PlayerId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClashInstruction {
    pub controller: PlayerId,
    pub repeat_process: bool,
    pub opponent: Option<PlayerId>,
    pub revealed: bool,
    pub cards: Vec<ClashCard>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClashCard {
    pub player: PlayerId,
    pub object: ObjectId,
    pub mana_value: i64,
    pub bottom: Option<bool>,
}
