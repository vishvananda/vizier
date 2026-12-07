//! Rules text decoding for attached Aura trigger patterns.

use vizier_rules::{
    ActionKind, Operation, Program, ProgramKind, ProposalKind, SelectorKind, ValueType,
};

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, ResolutionPaymentCost,
    ResolutionPaymentOutcome, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerCapture, TriggerControllerScope, TriggerEventKind, TriggerPlayer, TriggerStep,
    TriggerSubject,
};

use super::{
    fragments::{TokenBuilder, mana_cost_tokens},
    token::RulesTextErrorKind,
    token::RulesTextToken,
};

pub(super) fn activation_counter(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached activation counter");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let payment = ability.resolution_payment.as_ref().ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || !ordinary_trigger(ability)
        || ability.activation.is_some()
        || !ability.targets.is_empty()
        || trigger.event != TriggerEventKind::AbilityActivated
        || !trigger.additional_events.is_empty()
        || trigger.activation_cost_filter != TriggerActivationCostFilter::TapsSource
        || trigger.activation_kind_filter != TriggerActivationKindFilter::NonMana
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != TriggerSubject::AttachedObject
        || !trigger
            .captures
            .contains(&TriggerCapture::ActivatedStackAbility)
        || payment.payer != TriggerPlayer::AbilityController
        || payment.effect_on != ResolutionPaymentOutcome::Paid
        || payment.preparation_program.is_some()
        || !has_destroy_source_alternate(catalog, payment.alternate_program)
        || *program != crate::attached_trigger_programs::counter_activated_ability()
    {
        return Err(invalid());
    }
    let ResolutionPaymentCost::Fixed(cost) = &payment.cost else {
        return Err(invalid());
    };

    let mut output = TokenBuilder::default();
    output.text("Whenever a player activates an ability of enchanted creature with {T} in its activation cost that isn't a mana ability, you may pay ");
    output.extend(mana_cost_tokens(catalog, *cost)?);
    output.text(". If you do, counter that ability. If you don't, destroy this Aura.");
    Ok(output.finish())
}

pub(super) fn combat_payment(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached combat payment");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let payment = ability.resolution_payment.as_ref().ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || !ordinary_trigger(ability)
        || ability.activation.is_some()
        || !ability.targets.is_empty()
        || trigger.event != TriggerEventKind::AttackersDeclared
        || trigger.additional_events != [TriggerEventKind::BecomesBlocking]
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != TriggerSubject::AttachedObject
        || payment.payer != TriggerPlayer::AbilityController
        || payment.effect_on != ResolutionPaymentOutcome::Paid
        || payment.preparation_program.is_some()
        || !has_destroy_source_alternate(catalog, payment.alternate_program)
        || *program != crate::attached_trigger_programs::remove_attached_combatant()
    {
        return Err(invalid());
    }
    let ResolutionPaymentCost::Fixed(cost) = &payment.cost else {
        return Err(invalid());
    };

    let mut output = TokenBuilder::default();
    output.text("Whenever enchanted creature attacks or blocks, you may pay ");
    output.extend(mana_cost_tokens(catalog, *cost)?);
    output.text(". If you do, tap the creature, remove it from combat, and creatures it was blocking that had become blocked by only that creature this combat become unblocked. If you don't, destroy this Aura.");
    Ok(output.finish())
}

fn has_destroy_source_alternate(
    catalog: &DefinitionCatalog,
    alternate: Option<crate::ProgramId>,
) -> bool {
    let Some(program) = alternate.and_then(|id| catalog.program(id)) else {
        return false;
    };
    let [source] = program.parameters.as_slice() else {
        return false;
    };
    program.kind == ProgramKind::TriggerResolution
        && program.captures.is_empty()
        && source.value_type == ValueType::Target
        && matches!(program.operations.as_slice(), [
            Operation::ValidateTarget { target, target_spec: vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC },
            Operation::ConstBool { out: regeneration, value: true },
            Operation::ApplyAction { kind: ActionKind::DestroyObject, inputs, continuation_slot: None, item_bound: 1 },
            Operation::Return,
        ] if target == source && regeneration.value_type == ValueType::Bool && inputs.as_slice() == [*source, *regeneration])
}

pub(super) fn upkeep_modal(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("upkeep destroy-or-gain modal");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let choice = ability.mode_choice.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || !ordinary_trigger(ability)
        || ability.activation.is_some()
        || !ability.targets.is_empty()
        || trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
        || !trigger.additional_events.is_empty()
        || trigger.condition_program.is_some()
        || choice.allow_repetition
        || choice.modes.iter().any(|mode| !mode.targets.is_empty())
        || choice.minimum != 1
        || choice.maximum != 1
        || choice.modes.len() != 2
    {
        return Err(invalid());
    }

    let destroy = catalog
        .program(choice.modes[0].program)
        .ok_or_else(invalid)?;
    let life_gain = catalog
        .program(choice.modes[1].program)
        .ok_or_else(invalid)?;
    let amount = life_gain_amount(life_gain)
        .filter(|amount| *amount > 0)
        .ok_or_else(invalid)?;
    if !is_attached_destroy(destroy) {
        return Err(invalid());
    }

    let mut output = TokenBuilder::default();
    output.text(format!("At the beginning of your upkeep, choose one —\n• Destroy enchanted permanent.\n• You gain {amount} life."));
    Ok(output.finish())
}

pub(super) fn equipment_upkeep(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("attached Equipment creature destruction");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || !ordinary_trigger(ability)
        || ability.activation.is_some()
        || !ability.targets.is_empty()
        || trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::AttachedObject
    {
        return Err(invalid());
    }
    let condition = trigger
        .condition_program
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if !is_attached_equipment_creature_condition(condition)
        || !destroys_related_creatures(resolution)
    {
        return Err(invalid());
    }

    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, if enchanted Equipment is attached to a creature, destroy that creature.");
    Ok(output.finish())
}

pub(super) fn land_branch(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("attached-controller upkeep top-card branch");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || !ordinary_trigger(ability)
        || ability.activation.is_some()
        || !ability.targets.is_empty()
        || trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::AttachedController
        || trigger.subject != TriggerSubject::AttachedObject
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let (power, toughness) = modifier_values(program).ok_or_else(invalid)?;
    if *program != crate::attached_trigger_programs::reveal_land_or_modify(power, toughness) {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text(format!("At the beginning of the upkeep of enchanted creature's controller, that player reveals the top card of their library. If that card is a land card, destroy that creature. Otherwise, it gets {power:+}/{toughness:+} until end of turn."));
    Ok(output.finish())
}

fn is_attached_destroy(program: &Program) -> bool {
    let [target] = program.parameters.as_slice() else {
        return false;
    };
    matches!(program.kind, ProgramKind::TriggerResolution)
        && program.captures.is_empty()
        && target.value_type == ValueType::Target
        && matches!(
            program.operations.as_slice(),
            [
                Operation::ConstBool { out: regeneration, value: true },
                Operation::ApplyAction {
                    kind: ActionKind::DestroyObject,
                    inputs,
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ] if regeneration.value_type == ValueType::Bool && inputs.as_slice() == [*target, *regeneration]
        )
}

fn life_gain_amount(program: &Program) -> Option<i64> {
    let [player, ability] = program.parameters.as_slice() else {
        return None;
    };
    if program.kind != ProgramKind::TriggerResolution
        || !program.captures.is_empty()
        || player.value_type != ValueType::Player
        || ability.value_type != ValueType::Ability
    {
        return None;
    }
    let [
        Operation::ConstInt { out: amount, value },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (amount.value_type == ValueType::Int && inputs.as_slice() == [*player, *amount])
        .then_some(*value)
}

fn is_attached_equipment_creature_condition(program: &Program) -> bool {
    *program
        == crate::attached_trigger_programs::related_permanent_exists(
            vizier_rules::ObjectRelationKind::Attachment.runtime_tag(),
            i64::from(crate::PermanentType::Creature.runtime_bit()),
        )
}

fn destroys_related_creatures(program: &Program) -> bool {
    let [subject] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::Query {
            out: equipment,
            kind: vizier_rules::QueryKind::TargetObject,
            inputs: equipment_inputs,
        },
        Operation::ConstInt {
            out: relation,
            value: relation_value,
        },
        Operation::Select {
            out: related,
            selector: SelectorKind::RelatedObjectsOfObject,
            inputs: related_inputs,
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ConstInt {
            out: mask,
            value: mask_value,
        },
        Operation::Select {
            out: creatures,
            selector: SelectorKind::ObjectsInSetByCardType,
            inputs: filter_inputs,
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ConstBool {
            out: regeneration,
            value: true,
        },
        Operation::ApplyAction {
            kind: ActionKind::DestroyObjects,
            inputs,
            continuation_slot: None,
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    program.kind == ProgramKind::TriggerResolution
        && program.captures.is_empty()
        && subject.value_type == ValueType::Target
        && equipment_inputs.as_slice() == [*subject]
        && *relation_value == vizier_rules::ObjectRelationKind::Attachment.runtime_tag()
        && *mask_value == i64::from(crate::PermanentType::Creature.runtime_bit())
        && related_inputs.as_slice() == [*equipment, *relation]
        && filter_inputs.as_slice() == [*related, *mask]
        && inputs.as_slice() == [*creatures, *regeneration]
}

fn modifier_values(program: &Program) -> Option<(i64, i64)> {
    let Operation::If {
        else_operations, ..
    } = program.operations.last()?
    else {
        return None;
    };
    let values = else_operations
        .iter()
        .filter_map(|op| match op {
            Operation::ConstInt { value, .. } => Some(*value),
            _ => None,
        })
        .collect::<Vec<_>>();
    let [power, toughness] = values.as_slice() else {
        return None;
    };
    Some((*power, *toughness))
}

fn ordinary_trigger(ability: &AbilityDefinition) -> bool {
    ability.trigger.as_ref().is_some_and(|trigger| {
        trigger.observation_condition.is_none()
            && trigger.intervening_condition.is_none()
            && trigger.source_tap_condition == crate::SourceTapCondition::Any
            && trigger.from_zone.is_none()
            && trigger.to_zone.is_none()
            && trigger.object_filter.is_none()
            && !trigger.exclude_source
    })
}
