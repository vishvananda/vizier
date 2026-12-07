//! Source-blind rendering of detain's captured rule and target cardinality.
use super::fragments::{TokenBuilder, target_phrase};
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, TriggerEventKind, TriggerStep};
use vizier_rules::{ActionKind, CapturedRuleKind, DurationKind, Operation};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("detain captured target rule");
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let program = super::misc_render::resolution_program(catalog, ability)?;
    if !has_detain_shape(program, ability.trigger.is_some(), target.maximum) {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    match ability.trigger.as_ref() {
        None => output.text("Detain "),
        Some(trigger) if trigger.event == TriggerEventKind::ZoneChange => {
            output.text("When this creature enters, detain ");
        }
        Some(trigger)
            if trigger.event == TriggerEventKind::StepOrPhase
                && trigger.step == Some(TriggerStep::Upkeep) =>
        {
            output.text("At the beginning of your upkeep, detain ");
        }
        Some(_) => return Err(invalid()),
    }
    if target.minimum == 0 && target.maximum == 2 {
        output.text("up to two target ");
        for token in target_phrase(catalog, target)? {
            match token {
                RulesTextToken::CardType(_, _) => {
                    output.token(token);
                    output.text("s");
                }
                RulesTextToken::Text(text) => {
                    output.text(text.replace(" an opponent controls", " your opponents control"));
                }
                _ => output.token(token),
            }
        }
    } else if target.minimum == 1 && target.maximum == 1 {
        output.text("target ");
        output.extend(target_phrase(catalog, target)?);
    } else {
        return Err(invalid());
    }
    output.text(".");
    Ok(output.finish())
}

fn has_detain_shape(program: &vizier_rules::Program, triggered: bool, maximum: u16) -> bool {
    let mut operations = program.operations.as_slice();
    if triggered && maximum == 1 {
        let [
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            rest @ ..,
        ] = operations
        else {
            return false;
        };
        if program.parameters.first() != Some(target) {
            return false;
        }
        operations = rest;
    }
    match operations {
        [
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::Permanent,
            },
            Operation::ConstCapturedRule {
                out: rule,
                value: CapturedRuleKind::Detain,
            },
            action,
            Operation::Return,
        ] => {
            maximum == 1
                && program
                    .parameters
                    .first()
                    .is_some_and(|subject| applies_detain(action, *rule, *subject, *duration))
        }
        [
            Operation::ConstInt {
                out: group,
                value: 1,
            },
            Operation::Select {
                out: targets,
                selector: vizier_rules::SelectorKind::LegalTargetsInGroup,
                inputs,
                maximum: selected,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::Permanent,
            },
            Operation::ConstCapturedRule {
                out: rule,
                value: CapturedRuleKind::Detain,
            },
            Operation::ForEach {
                collection,
                item,
                maximum: iterated,
                authority: vizier_rules::IterationAuthority::FiniteCollection,
                operations: inner,
            },
            Operation::Return,
        ] => {
            maximum == 2
                && *selected == maximum
                && *iterated == maximum
                && collection == targets
                && inputs.len() == 2
                && program.parameters.first() == inputs.first()
                && inputs[1] == *group
                && inner.len() == 1
                && applies_detain(&inner[0], *rule, *item, *duration)
        }
        _ => false,
    }
}

fn applies_detain(
    operation: &Operation,
    rule: vizier_rules::Register,
    subject: vizier_rules::Register,
    duration: vizier_rules::Register,
) -> bool {
    matches!(operation, Operation::ApplyAction { kind: ActionKind::CreateRuleEffect, inputs, continuation_slot: None, item_bound: 1 } if inputs == &[rule, subject, duration])
}
