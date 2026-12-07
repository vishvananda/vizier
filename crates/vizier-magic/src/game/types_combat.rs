use vizier_core::PlayerId;

use crate::state::CombatStage;

use super::super::VisibleDefender;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleAttacker {
    pub attack_defender: Option<VisibleDefender>,
    pub attacker: u64,
    pub defender: PlayerId,
    pub band: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleBlocker {
    pub blocker: u64,
    pub attackers: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleCombat {
    pub id: u64,
    pub stage: CombatStage,
    pub defenders: Vec<PlayerId>,
    pub attackers: Vec<VisibleAttacker>,
    pub blockers: Vec<VisibleBlocker>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleAttackOption {
    pub defender_choices: Vec<VisibleDefender>,
    pub attacker: u64,
    pub defender: PlayerId,
    pub required: bool,
    pub blockers: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleBlockOption {
    pub blocker: u64,
    pub capacity: u32,
    pub required_count: u32,
    pub groups: Vec<VisibleBlockGroup>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleBlockGroup {
    pub attacker: u64,
    pub members: Vec<u64>,
    pub requirement_count: u32,
}
