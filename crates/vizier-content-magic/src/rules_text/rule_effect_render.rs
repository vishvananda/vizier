//! The direct captured-subject blocking prohibition uses the existing rule action.
use super::{AbilitySource, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityZone, DefinitionCatalog, TriggerControllerScope, TriggerEventKind,
    TriggerSubject,
};
use vizier_rules::{
    ActionKind, CapturedRuleKind, DurationKind, Operation, ProposalKind, ValueType,
};

pub(super) fn render_cant_block(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("direct target blocking prohibition");
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let [target, source, additional @ ..] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let operations = match (&ability.trigger, program.operations.as_slice()) {
        (None, operations) => operations,
        (
            Some(trigger),
            [
                Operation::ValidateTarget {
                    target: validated,
                    target_spec: 1,
                },
                operations @ ..,
            ],
        ) if validated == target
            && trigger.event == TriggerEventKind::ZoneChange
            && trigger.from_zone.is_none()
            && trigger.to_zone == Some(AbilityZone::Battlefield)
            && trigger.subject == TriggerSubject::Source
            && trigger.controller_scope == TriggerControllerScope::Any
            && trigger.object_filter.is_none() =>
        {
            operations
        }
        _ => return Err(invalid()),
    };
    let [
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ConstCapturedRule {
            out: rule,
            value: rule_value,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateRuleEffect,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        tail @ ..,
    ] = operations
    else {
        return Err(invalid());
    };
    if target.value_type != ValueType::Target
        || source.value_type != ValueType::Ability
        || inputs.as_slice() != [*rule, *target, *duration]
        || ability.targets.len() != 1
        || !matches!(
            rule_value,
            CapturedRuleKind::CantBlock | CapturedRuleKind::CantBlockSource
        )
    {
        return Err(invalid());
    }
    let draws = match (additional, tail) {
        ([], [Operation::Return]) => false,
        (
            [controller],
            [
                Operation::ConstInt {
                    out: count,
                    value: 1,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    inputs,
                },
                Operation::Return,
            ],
        ) if ability.kind == crate::AbilityKind::Spell
            && ability.trigger.is_none()
            && ability.activation.is_none()
            && *rule_value == CapturedRuleKind::CantBlock
            && controller.value_type == ValueType::Player
            && inputs.as_slice() == [*controller, *count] =>
        {
            true
        }
        _ => return Err(invalid()),
    };
    let mut output = super::fragments::TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(super::fragments::ability_activation_prefix(
            catalog, face, ability,
        )?);
    }
    if ability.trigger.is_some() {
        if *rule_value != CapturedRuleKind::CantBlock {
            return Err(invalid());
        }
        output.text("When ");
        output.extend(super::fragments::source_subject(
            catalog, face, ability, false,
        ));
        output.text(" enters, target ");
    } else {
        output.text("Target ");
    }
    output.extend(super::fragments::target_phrase(
        catalog,
        &ability.targets[0],
    )?);
    output.text(if *rule_value == CapturedRuleKind::CantBlockSource {
        " can't block this creature this turn."
    } else {
        " can't block this turn."
    });
    if draws {
        output.text(" Draw a card.");
    }
    if let Some(activation) = &ability.activation {
        output.extend(super::fragments::activation_suffix(
            catalog, face, activation,
        ));
    }
    Ok(output.finish())
}
