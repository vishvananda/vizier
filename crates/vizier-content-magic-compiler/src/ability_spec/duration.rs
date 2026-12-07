use super::ManaKind;
use vizier_rules::{DurationCondition, DurationPlayer, DurationStep};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EffectDuration {
    UntilEndOfTurn,
    UntilEndOfCombat,
    WhileSource,
    WhileSourceRemainsTapped,
    WhileConditions(Vec<DurationCondition>),
    UntilNextTurn {
        player: DurationPlayer,
    },
    UntilNextStep {
        player: DurationPlayer,
        step: DurationStep,
    },
    Permanent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifePaidManaPermissionSpec {
    pub life_cost: u32,
    pub mana_kind: ManaKind,
    pub mana_amount: u32,
    pub duration: EffectDuration,
}
