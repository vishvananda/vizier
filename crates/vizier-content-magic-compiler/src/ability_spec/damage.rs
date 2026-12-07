/// Upper bound applied when life gain is derived from a resolved damage event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageLifeGainLimit {
    /// The damaged player's prior life total or damaged object's prior
    /// toughness/loyalty, as applicable.
    DamagedRecipientBeforeDamage,
    /// Also caps the gain at the mana of this kind spent on the spell's X.
    DamagedRecipientAndManaSpentOnVariable(crate::ManaKind),
}

/// The selected objects each deal damage equal to their own power.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourcePowerDamage {
    AnnouncedTargets,
    CreatureSelfDamage,
    FilteredSources(vizier_content_magic::filtered_source_damage::SourceFilter),
}
