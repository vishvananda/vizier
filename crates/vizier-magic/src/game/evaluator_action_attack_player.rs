//! Retain both targets of a directed attack requirement.
use super::{EvaluationError, ProgramEffect, RegisterFile, target_value};
use crate::state::{ObjectReference, TargetRef};
use vizier_rules::{ActionKind, Register};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let invalid = || EvaluationError::UnsupportedAction(ActionKind::RequireAttackAtPlayer);
    let [target, player] = inputs else {
        return Err(invalid());
    };
    let TargetRef::Object(object) = target_value(registers, target.index)? else {
        return Err(invalid());
    };
    let TargetRef::Player(player) = target_value(registers, player.index)? else {
        return Err(invalid());
    };
    effects.push(ProgramEffect::CreateRuleEffect {
        rule: vizier_rules::CapturedRuleKind::AttackIfAble,
        subject: crate::game::rule_query_effect::Subject::DirectedAttack(
            ObjectReference::Live(*object),
            *player,
        ),
        duration: vizier_rules::DurationKind::UntilEndOfTurn,
    });
    Ok(())
}
