#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CardCastingRestriction {
    OpponentTurnBeforeAttackers,
    DeclareBlockersStep,
    CombatBeforeBlockers,
    CombatOnYourTurnBeforeBlockers,
    BeforeCombatDamage,
    DeclareAttackersStep,
    BeforeBlockers,
    OpponentUpkeep,
    NoPermanentNamedOnBattlefield,
    ControlledSnowLand,
    DeclareAttackersStepIfAttacked,
    /// Applies only when targets are chosen as the spell is cast.
    NoUntappedPermanentTargets,
}

/// Spell-level bound on the chosen value of X, independent of its effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VariableMaximum {
    ControlledSnowLands,
}

/// Mutate's alternative mana cost and an explicit permission to use it from a graveyard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MutateDefinition {
    pub cost: crate::CostExprId,
    pub from_graveyard: bool,
}
