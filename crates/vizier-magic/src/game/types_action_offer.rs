use vizier_content_magic::AbilityDefId;
use vizier_core::{PlayerId, StateRevision};

use crate::state::{EffectId, EndReason};

use super::{
    PendingVariable, TargetGroupRequest, VisibleAttackOption, VisibleBlockOption,
    VisibleManaRequirementKind, VisibleTarget, VisibleTriggeredManaSelection,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisibleActionKind {
    PlayFirst,
    DrawFirst,
    KeepOpeningHand,
    Mulligan,
    PlayLand,
    PlayBackFace,
    ActivateManaAbility,
    ActivateAbility,
    TakeSpecialAction,
    CastSpell,
    PassPriority,
    DeclareAttackers,
    DeclareBlockers,
    AssignCombatDamage,
    Concede,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionOffer {
    pub id: u64,
    pub kind: VisibleActionKind,
    pub source: Option<u64>,
    pub ability_ordinal: Option<u32>,
    /// Printed definition for an activated ability offer. Several distinct
    /// grants can use this definition with different effective ordinals.
    pub ability_definition: Option<AbilityDefId>,
    pub mana_kind: Option<crate::state::ManaKind>,
    pub triggered_mana_options: Vec<VisibleTriggeredManaSelection>,
    pub effect: Option<EffectId>,
    pub effect_handle: Option<crate::SemanticEffectHandle>,
    pub label: String,
    pub object_candidates: Vec<u64>,
    pub player_candidates: Vec<PlayerId>,
    pub banding_candidates: Vec<u64>,
    pub auto_payment_sources: Vec<u64>,
    pub damage_defaults: Vec<VisibleDamageDefault>,
    pub preview: Option<VisibleActionPreview>,
    pub priority_grant_id: u64,
    pub expiry_revision: StateRevision,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleDamageDefault {
    pub recipient: VisibleTarget,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleTerminal {
    pub winners: Vec<PlayerId>,
    pub reason: EndReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibleManaRequirement {
    pub kind: VisibleManaRequirementKind,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleManaSourceOffer {
    pub id: u64,
    pub source: Option<u64>,
    /// Bound recipient-graph identity for an offered effect mana source.
    pub effect_handle: Option<crate::SemanticEffectHandle>,
    /// Production-only identity, removed from a published player view.
    pub special_source: Option<EffectId>,
    pub ability_ordinal: u32,
    pub mana_kind: Option<crate::state::ManaKind>,
    /// An activation with a counter payment accepts any count from zero to this bound.
    pub counter_payment_limit: Option<u32>,
    /// Mana the variable activation produces without removing counters.
    pub counter_payment_base: u32,
    /// The permanent this particular source offer requires its payer to sacrifice.
    pub sacrifice: Option<u64>,
    pub triggered_mana_options: Vec<VisibleTriggeredManaSelection>,
    pub ability: String,
    pub output: String,
    pub restriction: String,
    pub cost: String,
}

impl VisibleManaSourceOffer {
    #[must_use]
    pub const fn is_delve(&self) -> bool {
        crate::game::payment::delve::is_delve_ordinal(self.ability_ordinal)
    }

    pub(in crate::game) fn counter_quote(
        &self,
        remaining: &[VisibleManaRequirement],
    ) -> Option<u32> {
        let limit = self.counter_payment_limit?;
        Some(
            remaining
                .iter()
                .fold(0_u32, |sum, requirement| {
                    sum.saturating_add(u32::try_from(requirement.amount).unwrap_or(u32::MAX))
                })
                .saturating_sub(self.counter_payment_base)
                .min(limit),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleSacrificeOffer {
    pub id: u64,
    pub object: u64,
    pub label: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VisibleActionPreview {
    pub variables: Vec<PendingVariable>,
    pub targets: Vec<TargetGroupRequest>,
    pub attacks: Vec<VisibleAttackOption>,
    pub blocks: Vec<VisibleBlockOption>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleDecisionSource {
    pub definition: vizier_content_magic::CardDefId,
    pub ability_ordinal: Option<u32>,
    pub is_ability: bool,
}
