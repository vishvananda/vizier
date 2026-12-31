//! Recognize a craft activation while staging its costs.
use super::{InitialMutation, MagicEventKind};
use crate::state::{ObjectRole, StackAbilityKind};
use vizier_content_magic::{AbilityKind, ActivationSourceDisposition, AdditionalCostDefinition};
use vizier_core::PlayerId;

/// A regular activation creates its stack object first in the final
/// batch, after paying its costs (602.2b). Only look for it while that
/// batch is still pending. Copies have no activation (707.10).
pub(super) fn craft_payer(
    pack: &crate::CardPack,
    pending: Option<&InitialMutation>,
) -> Option<PlayerId> {
    let InitialMutation::Events(events) = pending? else {
        return None;
    };
    let MagicEventKind::ObjectCreated { object, .. } = events.first()? else {
        return None;
    };
    let ObjectRole::StackAbility(stack) = &object.role else {
        return None;
    };
    if stack.kind != StackAbilityKind::Activated || stack.is_copy || stack.activation_cost.is_none()
    {
        return None;
    }
    let definition = pack.catalog().ability(stack.definition)?;
    (definition.kind == AbilityKind::Activated
        && definition.programs.resolution == Some(stack.program)
        && matches!(
            definition.additional_costs.as_slice(),
            [AdditionalCostDefinition::CraftMaterials(_)]
        )
        && definition.activation.as_ref().is_some_and(|activation| {
            !activation.is_mana_ability
                && activation.source_disposition == ActivationSourceDisposition::Exile
        }))
    .then_some(stack.controller)
}
