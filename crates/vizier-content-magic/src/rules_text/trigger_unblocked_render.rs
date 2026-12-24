use vizier_rules::{ActionKind, CombatMembershipKind, DurationKind, Operation, ValueType};

use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, PermanentType, SourceTapCondition,
    TriggerActivationCostFilter, TriggerActivationKindFilter, TriggerControllerScope,
    TriggerEventKind, TriggerSubject, decode_static_operation,
};

use super::decode::ProgramDecoder;
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, object_subject, target_phrase,
};
use super::token::{RulesTextErrorKind, RulesTextToken, TermCase};

pub(super) fn render_unblocked_attacker_remove(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "unblocked-attacker trigger definition",
        ))?;
    if trigger.event != TriggerEventKind::AttackerUnblocked
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.exclude_source
        || trigger.subject != TriggerSubject::CombatAttacker
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unblocked-attacker trigger filters",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "unblocked-attacker resolution program",
        ))?;
    let [source] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unblocked-attacker source parameter",
        ));
    };
    let [
        Operation::AsTarget {
            out: target,
            input: target_input,
        },
        Operation::ConstBool {
            out: tapped,
            value: false,
        },
        Operation::ApplyAction {
            kind: ActionKind::SetObjectTapped,
            inputs: tap_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::AsObjectSet {
            out: objects,
            input: object_input,
        },
        Operation::ConstCombatMembership {
            out: membership,
            value: CombatMembershipKind::Remove,
        },
        Operation::ApplyAction {
            kind: ActionKind::ChangeCombatMembership,
            inputs: membership_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unblocked-attacker resolution program",
        ));
    };
    if program.kind != vizier_rules::ProgramKind::TriggerResolution
        || !program.captures.is_empty()
        || source.value_type != ValueType::Object
        || target.value_type != ValueType::Target
        || tapped.value_type != ValueType::Bool
        || objects.value_type != ValueType::ObjectSet
        || membership.value_type != ValueType::CombatMembership
        || target_input != source
        || tap_inputs.as_slice() != [*target, *tapped]
        || object_input != source
        || membership_inputs.as_slice() != [*membership, *objects]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unblocked-attacker typed operands",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Whenever a creature attacks and isn't blocked this combat");
    output.text(", untap it and remove it from combat.");
    Ok(output.finish())
}

pub(super) fn render_unblocked_gain_control(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "unblocked control trigger",
        ))?;
    if trigger.event != TriggerEventKind::AttackerUnblocked
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.exclude_source
        || trigger.subject != TriggerSubject::Source
        || trigger.captures != [crate::TriggerCapture::DefendingPlayer]
        || !ability.additional_costs.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unblocked control trigger axes",
        ));
    }
    let [target_definition] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one unblocked control target",
        ));
    };
    if target_definition.minimum != 1
        || target_definition.maximum != 1
        || !target_definition.distinct
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "defending land target",
        ));
    }
    let crate::TargetPredicate::DefendingPlayerPermanentTypes(types) = &target_definition.predicate
    else {
        unreachable!("defending target predicate checked above")
    };
    if types.len() != 1
        || catalog
            .registries
            .card_types
            .get(types[0])
            .is_none_or(|entry| entry.external_id != "Land")
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one defending land target type",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "unblocked control resolution program",
        ))?;
    let decoder = ProgramDecoder::new(program)?;
    let [target, ability_parameter, controller, source] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unblocked control parameters",
        ));
    };
    if target.value_type != ValueType::Target
        || ability_parameter.value_type != ValueType::Ability
        || controller.value_type != ValueType::Player
        || source.value_type != ValueType::Object
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unblocked control parameter types",
        ));
    }
    decoder.require_validated_target(*target)?;
    let [rule, restricted, assignment_duration] =
        decoder.unique_action(ActionKind::CreateRuleEffect)?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unblocked control damage assignment operands",
        ));
    };
    if decoder.duration(*assignment_duration)? != DurationKind::UntilEndOfTurn
        || !program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ConstCapturedRule {
                    out,
                    value: vizier_rules::CapturedRuleKind::AssignsNoCombatDamage,
                } if out == rule
            )
        })
        || !program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::AsTarget { out, input } if out == restricted && input == source
            )
        })
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unblocked control source damage assignment",
        ));
    }
    let [action_ability, duration] = decoder.unique_action(ActionKind::CreateContinuousEffect)?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unblocked control action operands",
        ));
    };
    if *action_ability != *ability_parameter {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unblocked control action parameters",
        ));
    }
    let DurationKind::WhileConditions(conditions) = decoder.duration(*duration)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unblocked control duration",
        ));
    };
    if conditions
        != [vizier_rules::DurationCondition::ObjectControlledBy {
            object: vizier_rules::DurationObject::Source,
            player: vizier_rules::DurationPlayer::EffectController,
        }]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unblocked control duration condition",
        ));
    }
    let [continuous] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unblocked control contribution",
        ));
    };
    if decode_static_operation(catalog.program(*continuous).ok_or(
        RulesTextErrorKind::InvalidProgramShape("registered unblocked control contribution"),
    )?)
    .map_err(|_| RulesTextErrorKind::InvalidProgramShape("typed control contribution"))?
        != (crate::StaticOperation::SetCapturedController {
            target_capture: 0,
            controller_capture: 1,
        })
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "typed unblocked control contribution",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(object_subject(catalog, face, false));
    output.text(" attacks and isn't blocked, you may gain control of target ");
    output.extend(target_phrase(catalog, target_definition)?);
    output.text(" for as long as you control ");
    output.extend(object_subject(catalog, face, false));
    output.text(". If you do, ");
    output.extend(object_subject(catalog, face, false));
    output.text(" assigns no combat damage this turn.");
    Ok(output.finish())
}

/// Renders "Until end of turn, whenever a creature you control attacks and
/// isn't blocked, you may choose to have it deal damage equal to its power to a
/// target creature. If you do, it assigns no combat damage this turn."
pub(super) fn render_delayed_unblocked_power_damage(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let armed = catalog
        .linked_ability_pair(ability.id)
        .and_then(|linked| catalog.ability(linked))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "linked unblocked-attacker ability",
        ))?;
    let trigger = armed
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "unblocked-attacker trigger",
        ))?;
    if trigger.event != TriggerEventKind::AttackerUnblocked
        || trigger.subject != TriggerSubject::CombatAttacker
        || trigger.controller_scope != TriggerControllerScope::SourceController
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unblocked-attacker trigger",
        ));
    }
    let [target] = armed.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one required damage target",
        ));
    };
    if target.minimum != 1
        || target.maximum != 1
        || !armed
            .traits
            .contains(&crate::AbilityTrait::OptionalResolution)
        || !matches!(&target.predicate, crate::TargetPredicate::PermanentTypes(types)
            if types.as_slice() == catalog.registries.card_types.id_for(PermanentType::Creature.oracle_name()).as_slice())
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "required damage target",
        ));
    }
    let program = armed
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "unblocked-attacker resolution",
        ))?;
    if *program != crate::attached_combat_power_damage_program() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "power damage that replaces combat damage",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text(
        "Until end of turn, whenever a creature you control attacks and isn't blocked, you may choose to have it deal damage equal to its power to a target ",
    );
    output.token(RulesTextToken::CardType(
        catalog
            .registries
            .card_types
            .id_for(PermanentType::Creature.oracle_name())
            .ok_or(RulesTextErrorKind::MissingSemanticToken(
                super::SemanticTokenKind::CardType,
            ))?,
        TermCase::Lowercase,
    ));
    output.text(". If you do, it assigns no combat damage this turn.");
    Ok(output.finish())
}

pub(super) fn render_delayed_target_life_gain(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one delayed attacker target",
        ));
    };
    if ability.activation.is_none() || ability.trigger.is_some() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "delayed attacker activation metadata",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("This turn, when target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(" attacks and isn't blocked, you may gain life equal to its power. If you do, it assigns no combat damage this turn.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}
