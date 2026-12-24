//! Library choice and resume contracts.
use super::{
    ActionKind, Lowered, Lowering, NodeActivation, NodeBody, NodeCapability, TYPE, action_kinds,
    activation, ir,
};

/// Check for a second object choice before committing the activation.
pub(super) fn check_library_activation(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    activation: &NodeActivation,
    body: &NodeBody,
) -> Lowered<()> {
    if let ir::Ability::Activated { body: source, .. } = ability
        && activation::library_payment::eligible(activation, body, source)
    {
        return Ok(());
    }
    // A sacrificed source can find a land by type or subtype.
    // A fixed life payment needs no second object choice.
    let sacrifice_search = (has_preselected_library_choice(body) || body.single_library_search)
        && activation.source_disposition == crate::ActivationSourceDisposition::Sacrifice
        && body.object_choice.as_ref().is_some_and(|choice| {
            choice.maximum == 1
                && !choice.reveal
                && (matches!(
                    choice.predicate,
                    crate::TargetSpecPredicate::SourceControllerZoneCardsWithAnySubtype {
                        zone: crate::AbilityZone::Library,
                        ..
                    }
                ) || matches!(
                    &choice.predicate,
                    crate::TargetSpecPredicate::ZoneCards {
                        zone: crate::AbilityZone::Library, card_types, ..
                    } if card_types.as_slice() == [crate::PermanentType::Land]
                ))
        });
    let fixed_life_only = activation.additional_costs.iter().all(|cost| {
        matches!(
            cost,
            crate::AdditionalCostSpec::PayLife(crate::NumberExpr::Constant(1..))
        )
    });
    // A search at its own instruction takes its choice as it resolves and
    // reads no input of the cost, so any cost can come before it (rules
    // 602.2b and 701.23b). The other two forms bind the found cards through
    // the list of objects that the activation also pays with.
    if (has_preselected_library_choice(body) || body.single_library_search)
        && !activation.additional_costs.is_empty()
        && !(sacrifice_search && fixed_life_only)
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("library choice after object costs"),
        ));
    }
    if has_preselected_library_choice(body)
        && body
            .object_choice
            .as_ref()
            .is_some_and(|choice| choice.maximum == 1)
        && !body.revealed_hand_library
        && !sacrifice_search
        && !(lowering.zones.as_deref() == Some(&[crate::AbilityZone::Hand])
            && activation.source_disposition.discards_source())
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("single-card library choice"),
        ));
    }
    Ok(())
}

/// The search owner binds its typed resolution choice and selected set.
/// Other trigger choices follow their own resolution contracts.
pub(super) fn has_preselected_library_choice(body: &NodeBody) -> bool {
    body.preselected_library
}

/// A body that reads its source as it resolves. A cost that moves objects can
/// change that source first.
pub(super) fn after_object_costs(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    activation: &NodeActivation,
    body: &NodeBody,
) -> Lowered<()> {
    if body.program == crate::compiler_ordered_zones::attached_library::lower_program()
        && (activation.source_disposition != crate::ActivationSourceDisposition::None
            || activation.may_choose_cost_object())
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("attached library shuffle after object costs"),
        ));
    }
    // The implicit attachment action reads the source at resolution. Object
    // costs can change that relation while the ability is being activated;
    // admit those only when their source snapshot contract is established.
    if action_kinds(&body.program).contains(&ActionKind::PositionAttachedObjectInLibrary)
        && (activation.source_disposition != crate::ActivationSourceDisposition::None
            || !activation.additional_costs.is_empty()
            || activation.dynamic_mana_cost.is_some())
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("attached library position after object costs"),
        ));
    }
    Ok(())
}
