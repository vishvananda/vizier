#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CardCastingRestriction {
    DeclareBlockersStep,
    CombatBeforeBlockers,
    BeforeCombatDamage,
    NoPermanentNamedOnBattlefield,
    /// Applies only when targets are chosen as the spell is cast.
    NoUntappedPermanentTargets,
    /// The same restriction as an Aura of a creature prints it. Every target
    /// of such a spell is a creature (rule 303.4a).
    NoUntappedCreatureTargets,
    /// During proposal only, a permanent controlled by the caster grants flash.
    FlashIfTargetsControlledPermanent,
}

/// Spell-level bound on the chosen value of X, independent of its effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VariableMaximum {
    ControlledSnowLands,
    /// The greatest toughness among creatures that the caster controls.
    GreatestControlledToughness,
    /// The number of players in the game.
    PlayersInGame,
}

/// Mutate's alternative mana cost and an explicit permission to use it from a graveyard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MutateDefinition {
    pub cost: crate::CostExprId,
    pub from_graveyard: bool,
}
