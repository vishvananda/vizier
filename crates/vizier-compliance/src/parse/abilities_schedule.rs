//! Source adapters for independent activation windows and scheduled payloads.

use super::{ComplianceError, Statement, children, invalid_at, operation, proto, rule_key_value};
use crate::Token;

fn words<'a>(tokens: &'a [Token], statement: &Statement) -> Result<Vec<&'a str>, ComplianceError> {
    tokens
        .iter()
        .map(|token| {
            super::token_word(Some(token)).ok_or_else(|| {
                invalid_at(
                    &statement.span,
                    "timing and schedule operands must be identifiers",
                )
            })
        })
        .collect()
}

pub(super) fn timing(
    tokens: &[Token],
    statement: &Statement,
) -> Result<proto::ActivationTiming, ComplianceError> {
    use proto::activation_timing::Kind;
    let words = words(tokens, statement)?;
    let mut result = proto::ActivationTiming::default();
    result.kind = match words.as_slice() {
        ["any"] => Kind::Any,
        ["controller_turn"] => Kind::ControllerTurn,
        ["sorcery"] => Kind::Sorcery,
        ["opponent_turn_before_attackers"] => Kind::OpponentTurnBeforeAttackers,
        ["combat"] => Kind::Combat,
        ["continuously_controlled_since_turn_start"] => Kind::ContinuouslyControlledSinceTurnStart,
        ["step", step, turn @ ("any_turn" | "activators_turn")] => {
            result.step = match *step {
                "upkeep" => proto::Step::Upkeep,
                "draw" => proto::Step::Draw,
                "beginning_of_combat" => proto::Step::BeginningOfCombat,
                "end_of_combat" => proto::Step::EndOfCombat,
                "end" => proto::Step::End,
                _ => return Err(invalid_at(&statement.span, "unsupported activation step")),
            }
            .into();
            result.on_activators_turn = *turn == "activators_turn";
            Kind::Step
        }
        _ => return Err(invalid_at(&statement.span, "unsupported activation timing")),
    }
    .into();
    Ok(result)
}

pub(super) fn parse(statement: &Statement) -> Result<proto::ScheduledEffect, ComplianceError> {
    let words = words(&statement.head, statement)?;
    let next_step = match words.as_slice() {
        ["schedule", "next_end_step"] => proto::Step::End,
        ["schedule", "next_end_of_combat_step"] => proto::Step::EndOfCombat,
        ["schedule", "next_draw_step"] => proto::Step::Draw,
        _ => {
            return Err(invalid_at(
                &statement.span,
                "unsupported scheduled boundary",
            ));
        }
    };
    let [payload] = children(statement)? else {
        return Err(invalid_at(
            &statement.span,
            "schedule requires exactly one payload",
        ));
    };
    if payload.children.is_some() {
        return Err(invalid_at(
            &payload.span,
            "scheduled payload cannot contain a block",
        ));
    }
    let payload_words = self::words(&payload.head, payload)?;
    let effect = match payload_words.as_slice() {
        ["destroy", "source"] => operation("destroy", vec![rule_key_value("source")]),
        ["move", "source", "owner_hand"] => operation(
            "move",
            vec![rule_key_value("source"), rule_key_value("owner_hand")],
        ),
        _ => return Err(invalid_at(&payload.span, "unsupported scheduled payload")),
    };
    Ok(proto::ScheduledEffect {
        next_step: next_step.into(),
        effect: Some(effect),
    })
}
