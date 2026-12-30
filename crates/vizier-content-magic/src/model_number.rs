/// Shared arithmetic structure with Magic's variable and query vocabulary.
pub type NumberExpr = vizier_content_text::number::NumberExpr<NumberVariable, NumberQuery>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumberQuery {
    ControllerNonhandSpellsCastThisTurn,
    /// Matching symbols among this invocation's chosen objects, scaled for one life change.
    SelectedManaSymbols {
        color: crate::ManaColor,
        per_symbol: i64,
    },
    /// Distinct basic land types among lands the resolving ability controller controls.
    ControlledBasicLandTypeCount,
    /// Distinct colors among the resolving ability controller's permanents.
    ControlledPermanentColorCount,
    /// Cards of this type in the resolving ability controller's graveyard.
    GraveyardCardTypeCount(crate::PermanentType),
    /// A multiple of the source spell's kicker payments captured on entry.
    TimesKicked(u16),
    /// Creatures currently attacking under the resolving ability controller.
    ControllerAttackingCreatureCount,
    /// Distinct opponents attacked directly by declared creatures this combat.
    ControllerOpponentsAttackedThisCombat,
    /// Battlefield creatures of this color controlled by the ability controller.
    ControlledColoredCreaturesCount(crate::ManaColor),
    /// Creatures controlled by the ability controller with a counter of this kind.
    ControlledCreaturesWithCounterCount(crate::CounterKind),
    /// Creatures controlled by the resolving ability controller.
    ControlledCreatureCount,
    /// Cards in the hand of the payer of a cost.
    ControllerHandCardCount,
    /// Distinct colors in the union of the cost payer's commanders' color identities.
    ControllerCommanderColorCount,
    /// Current power of the object selected as an additional cost and preserved as last-known information.
    AdditionalCostObjectPower,
    /// Counters on the specific object that granted this ability.
    GrantingObjectCounterCount(crate::CounterKind),
    /// Counters on the resolving ability's source object.
    SourceCounterCount(crate::CounterKind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumberVariable {
    Star,
    ChosenX,
    TargetManaValue,
    /// The resolving ability controller's persistent player speed.
    ControllerSpeed,
}
