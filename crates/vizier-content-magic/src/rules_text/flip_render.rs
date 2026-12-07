//! Decode the shared flip action and its non-intervening state condition.
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, object_subject,
};
use super::token::{RulesTextErrorKind, RulesTextToken, TermCase};
use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, TriggerEventKind};
use vizier_rules::{ActionKind, Operation, ProgramKind, Register, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("flip source");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let source = Register::new(0, ValueType::Target);
    if program.parameters != [source]
        || program.operations
            != [
                Operation::ApplyAction {
                    kind: ActionKind::FlipObject,
                    inputs: vec![source],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ]
        || !ability.targets.is_empty()
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    match ability.kind {
        AbilityKind::Activated => {
            if program.kind != ProgramKind::Resolution {
                return Err(invalid());
            }
            let activation = ability.activation.as_ref().ok_or_else(invalid)?;
            output.extend(ability_activation_prefix(catalog, face, ability)?);
            output.text("Flip ");
            output.extend(object_subject(catalog, face, false));
            output.text(".");
            output.extend(activation_suffix(catalog, face, activation));
        }
        AbilityKind::Triggered => {
            let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
            if program.kind != ProgramKind::TriggerResolution
                || trigger.event != TriggerEventKind::StateTrigger
                || trigger.step.is_some()
                || !trigger.additional_events.is_empty()
                || trigger.condition_program.is_some()
                || trigger.intervening_condition.is_some()
                || trigger.from_zone.is_some()
                || trigger.to_zone.is_some()
                || trigger.object_filter.is_some()
                || !trigger.captures.is_empty()
                || trigger.exclude_source
                || trigger.subject != crate::TriggerSubject::Any
                || trigger.controller_scope != crate::TriggerControllerScope::SourceController
                || trigger.source_tap_condition != crate::SourceTapCondition::Any
            {
                return Err(invalid());
            }
            match &trigger.observation_condition {
                Some(crate::TriggerObservationCondition::SourceHasKeyword(keyword)) => {
                    output.text("When ");
                    output.extend(object_subject(catalog, face, false));
                    output.text(" has ");
                    output.token(RulesTextToken::Keyword(*keyword, TermCase::Lowercase));
                    output.text(", flip it.");
                }
                Some(crate::TriggerObservationCondition::PermanentSet(condition))
                    if condition.negated
                        && condition.predicate == crate::PermanentSetPredicate::default() =>
                {
                    let crate::PermanentSetQuantifier::SourceControllerLifeAtMost(maximum) =
                        condition.quantifier
                    else {
                        return Err(invalid());
                    };
                    let minimum = maximum.checked_add(1).ok_or_else(invalid)?;
                    output.text(format!("When you have {minimum} or more life, flip "));
                    output.extend(object_subject(catalog, face, false));
                    output.text(".");
                }
                _ => return Err(invalid()),
            }
        }
        AbilityKind::Spell | AbilityKind::Static => return Err(invalid()),
    }
    Ok(output.finish())
}
