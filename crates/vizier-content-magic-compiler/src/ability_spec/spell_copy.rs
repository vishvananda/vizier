//! Spell-copy subjects share one compiler effect and the runtime copy owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpellCopySpec {
    Target {
        replacement_colors: Option<Vec<crate::ManaColor>>,
    },
    SourceForConspirePayment,
    SourceForPriorCasts,
    SourceForReplicatePayments(vizier_content_magic::ReplicateCost<crate::ManaCostExpr>),
    SourceOnce,
    /// A nonlegendary copy whose copiable starting loyalty is the announced X.
    SourceOnceWithLoyaltyX,
    SourceActivatedAbility,
}
