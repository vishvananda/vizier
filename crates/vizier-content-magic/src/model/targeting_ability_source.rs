use super::{CardNameId, CardTypeId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetingAbilitySource {
    pub card_type: CardTypeId,
    /// Absent in older packs that use the activating object's current name.
    pub name: Option<CardNameId>,
}
