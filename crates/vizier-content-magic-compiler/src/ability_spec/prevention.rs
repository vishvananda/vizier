#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreventionPaymentSpec {
    pub mana_cost: ManaCostExpr,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DamagePreventionAmount {
    Next(NumberExpr),
    All,
    AllBut(NumberExpr),
    HalfRoundedDown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageSourceSpec {
    Any,
    Source,
    Target,
    FlyingCreatures,
    AttackingCreaturesWithoutFlying,
    Chosen { color: Option<ManaColor> },
    ChosenColors(u8),
    ChosenPermanentType(PermanentType),
    ChosenUnblockedCreature,
    UnblockedCombatCreatures,
    AttackingCreaturesOfColor(ManaColor),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamagePreventionSubject {
    Recipient(EffectRecipient),
    All,
    ToAndBy(EffectRecipient),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreventedDamageKind {
    Any,
    Combat,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DamagePreventionRider {
    None,
    RepeatablePayment(PreventionPaymentSpec),
    GainLifeEqualToPrevented,
    /// One `counter` for each `per` damage the shield prevented, placed at the
    /// beginning of the next end step.
    PutCountersEqualToPrevented {
        counter: CounterKind,
        per: i64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DamageReplacementAmount {
    Next(NumberExpr),
    All,
}
