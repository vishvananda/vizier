//! Read only public operands when projecting the question. The selected
//! object remains a hidden selection in the staged progress record.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::game::{EngineFault, MagicEngine};
use crate::state::{EvaluationValue, ObjectReference, ProgramEvaluation, ZoneKind};
use vizier_core::PlayerId;
use vizier_rules::{DecisionKind, Operation, Register, SelectorKind};

pub(in crate::game) enum Question<'a> {
    Hand(&'a str),
    Greater(i64),
    Reveal { name: &'a str, answer: bool },
}

impl Question<'_> {
    pub(in crate::game) fn conceals_selection(&self) -> bool {
        match self {
            Self::Greater(_) => true,
            Self::Hand(_) | Self::Reveal { .. } => false,
        }
    }

    pub(in crate::game) fn label(&self, yes: bool) -> String {
        match self {
            Self::Hand(name) => {
                let verb = if yes { "is" } else { "is not" };
                format!("{name} {verb} in their hand")
            }
            Self::Greater(bound) => {
                let test = if yes { "greater than" } else { "at most" };
                format!("Mana value is {test} {bound}")
            }
            Self::Reveal { name, answer } => {
                let action = if yes {
                    "Reveal hand"
                } else {
                    "Keep hand hidden"
                };
                let guess = if *answer { "present" } else { "absent" };
                format!("{action} ({name} guessed {guess})")
            }
        }
    }
}

fn read(evaluation: &ProgramEvaluation, register: Register) -> Option<&EvaluationValue> {
    evaluation
        .continuation
        .registers
        .values
        .get(usize::from(register.index))?
        .as_ref()
}

pub(super) fn validate_hand_card(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
    owner: PlayerId,
    cards: Register,
) -> Result<(), EngineFault> {
    let invalid = EngineFault::InvalidInFlightChoices;
    let Some(EvaluationValue::ObjectSet(selected)) = read(evaluation, cards) else {
        return Err(invalid);
    };
    let [ObjectReference::Live(card)] = selected.as_slice() else {
        return Err(invalid);
    };
    if engine
        .state
        .active_object(*card)
        .is_some_and(|row| row.location == engine.location(ZoneKind::Hand, Some(owner)))
        && engine.owner(*card) == Some(owner)
    {
        Ok(())
    } else {
        Err(invalid)
    }
}

fn card_name<'a>(
    engine: &'a MagicEngine,
    evaluation: &ProgramEvaluation,
    register: Register,
) -> Result<&'a str, EngineFault> {
    let Some(EvaluationValue::CardName(name)) = read(evaluation, register) else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    engine
        .pack
        .catalog()
        .registries
        .card_names
        .get(*name)
        .map(|entry| entry.external_id.as_str())
        .ok_or(EngineFault::InvalidInFlightChoices)
}

/// A guess is identified by the verified selector that feeds the current
/// decision, including when it occurs inside a nonempty selection branch.
pub(in crate::game) fn question<'a>(
    engine: &'a MagicEngine,
    evaluation: &ProgramEvaluation,
) -> Result<Option<Question<'a>>, EngineFault> {
    let Some((program, _)) = engine.pack.verified_program(evaluation.program) else {
        return Ok(None);
    };
    let Some(position) = super::staged_prefix::waiting_position(&evaluation.continuation.cursor)
    else {
        return Ok(None);
    };
    let Some(blocks) = position.blocks(program) else {
        return Ok(None);
    };
    let Some(prefix) = blocks.last().and_then(|block| block.get(..=position.at)) else {
        return Ok(None);
    };
    let [
        before @ ..,
        Operation::Select {
            out,
            selector,
            inputs,
            ..
        },
        Operation::Choose {
            options,
            kind: DecisionKind::Boolean,
            ..
        },
    ] = prefix
    else {
        return Ok(None);
    };
    if out != options {
        return Ok(None);
    }
    let invalid = EngineFault::InvalidInFlightChoices;
    if *selector == SelectorKind::HandNameGuessOptions {
        let [_, name] = inputs.as_slice() else {
            return Err(invalid);
        };
        return Ok(Some(Question::Hand(card_name(engine, evaluation, *name)?)));
    }
    if *selector == SelectorKind::ManaValueGuessOptions {
        let [owner, cards, threshold] = inputs.as_slice() else {
            return Err(invalid);
        };
        let (Some(EvaluationValue::Player(owner)), Some(EvaluationValue::Int(bound))) =
            (read(evaluation, *owner), read(evaluation, *threshold))
        else {
            return Err(invalid);
        };
        validate_hand_card(engine, evaluation, *owner, *cards)?;
        return Ok(Some(Question::Greater(*bound)));
    }
    if *selector == SelectorKind::BooleanOptions
        && let [
            ..,
            Operation::Select {
                selector: SelectorKind::HandNameGuessOptions,
                inputs,
                out,
                ..
            },
            Operation::Choose {
                kind: DecisionKind::Boolean,
                options,
                out: answer,
                ..
            },
        ] = before
        && out == options
    {
        let [_, name] = inputs.as_slice() else {
            return Err(invalid);
        };
        let Some(EvaluationValue::Bool(answer)) = read(evaluation, *answer) else {
            return Err(invalid);
        };
        return Ok(Some(Question::Reveal {
            name: card_name(engine, evaluation, *name)?,
            answer: *answer,
        }));
    }
    Ok(None)
}
