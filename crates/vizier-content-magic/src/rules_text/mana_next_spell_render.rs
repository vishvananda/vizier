use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, TargetPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerSubject,
};
use vizier_rules::{
    ActionKind, DecisionKind, DurationKind, Operation, ProgramKind, QueryKind, SelectorKind,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let amount = decode(catalog, ability)?;
    let activation = ability.activation.as_ref().expect("decoded activation");
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Target player adds ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(amount),
        style: NumberStyle::Word,
    }));
    output.text(" mana of any one color. The next spell they cast this turn has cascade.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

fn decode(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<i64, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("target player mana and next spell ability");
    let activation = ability.activation.as_ref().ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Activated
        || activation.is_mana_ability
        || program.kind != ProgramKind::Resolution
        || !program.captures.is_empty()
    {
        return Err(invalid());
    }
    let [target_spec] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    if target_spec.predicate != TargetPredicate::Player {
        return Err(invalid());
    }
    let [target, source_ability] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::Query {
            out: player,
            kind: QueryKind::TargetController,
            inputs: player_inputs,
        },
        Operation::Select {
            out: options,
            selector: SelectorKind::ColorOptions,
            inputs: options_inputs,
            maximum: 5,
        },
        Operation::Choose {
            out: color,
            player: chooser,
            options: chosen_options,
            kind: DecisionKind::Color,
            continuation_slot: 0,
            maximum: 1,
        },
        Operation::ConstInt {
            out: amount_register,
            value: amount,
        },
        Operation::ApplyAction {
            kind: ActionKind::ProduceColoredMana,
            inputs: mana_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::DeferSpellAbility,
            inputs: grant_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if target.value_type != vizier_rules::ValueType::Target
        || source_ability.value_type != vizier_rules::ValueType::Ability
        || player.value_type != vizier_rules::ValueType::Player
        || options.value_type != vizier_rules::ValueType::DecisionOptionSet
        || color.value_type != vizier_rules::ValueType::Color
        || amount_register.value_type != vizier_rules::ValueType::Int
        || duration.value_type != vizier_rules::ValueType::Duration
        || !distinct(&[
            *target,
            *source_ability,
            *player,
            *options,
            *color,
            *amount_register,
            *duration,
        ])
        || validated != target
        || player_inputs.as_slice() != [*target]
        || !options_inputs.is_empty()
        || chooser != player
        || chosen_options != options
        || *amount < 1
        || mana_inputs.as_slice() != [*player, *color, *amount_register]
        || grant_inputs.as_slice() != [*source_ability, *target, *duration]
    {
        return Err(invalid());
    }
    let linked = catalog
        .linked_ability_with_role(ability.id, crate::AbilityLinkRole::Pair)
        .and_then(|id| catalog.ability(id))
        .ok_or_else(invalid)?;
    if !cascade_payload(linked, catalog)
        || linked.owner != ability.owner
        || !ability.link.is_some_and(|link| {
            link.role == crate::AbilityLinkRole::LinkedReference
                && linked.link.is_some_and(|pair| {
                    pair.role == crate::AbilityLinkRole::Pair && pair.group == link.group
                })
        })
        || catalog.linked_ability_with_role(linked.id, crate::AbilityLinkRole::LinkedReference)
            != Some(ability.id)
    {
        return Err(invalid());
    }
    Ok(*amount)
}

fn distinct(registers: &[vizier_rules::Register]) -> bool {
    registers.iter().enumerate().all(|(index, register)| {
        registers[..index]
            .iter()
            .all(|prior| prior.index != register.index)
    })
}

fn cascade_payload(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    let Some(trigger) = ability.trigger.as_ref() else {
        return false;
    };
    let Some(payload) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return false;
    };
    ability.kind == AbilityKind::Triggered
        && ability.active_zones.zones == [crate::AbilityZone::Stack]
        && ability.targets.is_empty()
        && ability.captures.is_empty()
        && ability.activation.is_none()
        && trigger.event == TriggerEventKind::SpellCast
        && trigger.controller_scope == TriggerControllerScope::SourceController
        && trigger.subject == TriggerSubject::Source
        && trigger.additional_events.is_empty()
        && trigger.captures.is_empty()
        && trigger.step.is_none()
        && trigger.condition_program.is_none()
        && trigger.intervening_condition.is_none()
        && trigger.observation_condition.is_none()
        && trigger.from_zone.is_none()
        && trigger.to_zone.is_none()
        && trigger.object_filter.is_none()
        && !trigger.exclude_source
        && trigger.source_tap_condition == crate::SourceTapCondition::Any
        && trigger.activation_cost_filter == crate::TriggerActivationCostFilter::Any
        && trigger.activation_kind_filter == crate::TriggerActivationKindFilter::Any
        && trigger.zone_change_reason == crate::ZoneChangeReasonFilter::Any
        && payload.kind == ProgramKind::TriggerResolution
        && payload.parameters.is_empty()
        && payload.captures.is_empty()
        && matches!(payload.operations.as_slice(), [Operation::ApplyAction { kind: ActionKind::Cascade, inputs, continuation_slot: Some(0), item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS }, Operation::Return] if inputs.is_empty())
}

pub(super) fn capture_free_payload(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> bool {
    catalog.ability(ability.id) == Some(ability)
        && catalog
            .linked_ability_with_role(ability.id, crate::AbilityLinkRole::LinkedReference)
            .and_then(|id| catalog.ability(id))
            .is_some_and(|producer| {
                catalog.linked_ability_pair(producer.id) == Some(ability.id)
                    && decode(catalog, producer).is_ok()
            })
}
