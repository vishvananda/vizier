use vizier_content_magic::{
    AbilityAst, EffectSpec, HandResetDraw, HandResetMovement, HandShufflePlayers,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use crate::ComplianceError;
use crate::content_support::{composed_spell, positive_i64_operand};

pub(super) fn structured(
    operation: &proto::TypedOperation,
) -> Result<Option<AbilityAst>, ComplianceError> {
    let movement = match operation.operation_key.as_str() {
        "each_player_discard_hand_then_draw" => HandResetMovement::Discard,
        "each_player_shuffle_hand_graveyard_then_draw" => HandResetMovement::ShuffleIntoLibrary {
            include_graveyard: true,
        },
        _ => return Ok(None),
    };
    let [count] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "local hand reset requires one positive draw count",
        ));
    };
    let count = positive_i64_operand(count, "local hand-reset draw count")?;
    let effect = EffectSpec::ResetHands {
        players: HandShufflePlayers::All,
        movement,
        draw: HandResetDraw::Fixed(count),
    };
    Ok(Some(composed_spell(Vec::new(), vec![effect], None)))
}
