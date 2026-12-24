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
    /// No accepted declaration leaves this attacker out.
    pub required: bool,
    pub blockers: Vec<u64>,
    /// The attack requirements that this attacker obeys by attacking the
    /// defending player for free.
    pub requirement_count: u32,
    /// The same for a planeswalker or battle of `defender_choices`.
    pub other_requirement_count: u32,
}

/// The most creatures that can attack this defender (rule 508.1c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibleAttackLimit {
    /// `None` limits all attackers.
    pub defender: Option<VisibleDefender>,
    pub most: u32,
}

/// A requirement to attack with at least one creature (rule 508.1d).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibleAttackDemand {
    /// The player who, or whose planeswalker, must be attacked. `None` is
    /// any attack.
    pub defender: Option<PlayerId>,
    /// The requirements that one such attack obeys.
    pub count: u32,
}

/// The public limits of one declaration.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VisibleCombatLimits {
    pub attackers: Vec<VisibleAttackLimit>,
    /// The creatures that can still be declared as blockers.
    pub blockers: Option<u32>,
    /// The sum of `requirement_count`, `other_requirement_count` and the
    /// counts of the met demands that an attack declaration must reach (rule
    /// 508.1d).
    pub attack_requirements: u32,
    pub demands: Vec<VisibleAttackDemand>,
}

impl VisibleCombatLimits {
    /// Whether an attack declaration is judged as a whole and not by the
    /// `required` mark of each option.
    #[must_use]
    pub fn judges_attack(&self) -> bool {
        !self.attackers.is_empty() || !self.demands.is_empty()
    }

    #[must_use]
    pub fn admits_blockers(&self, count: usize) -> bool {
        self.blockers.is_none_or(|most| count <= most as usize)
    }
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
