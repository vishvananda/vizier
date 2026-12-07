use super::{
    ComplianceError, Statement, integer_value, invalid_at, operation, proto, token_integer,
    token_word,
};

pub(super) fn parse(ability: &Statement) -> Result<Option<proto::TypedOperation>, ComplianceError> {
    let Some(
        key @ ("each_player_discard_hand_then_draw"
        | "each_player_shuffle_hand_graveyard_then_draw"),
    ) = token_word(ability.head.get(1))
    else {
        return Ok(None);
    };
    if ability.head.len() != 3 {
        return Ok(None);
    }
    let count = token_integer(ability.head.get(2))
        .filter(|count| *count > 0)
        .ok_or_else(|| invalid_at(&ability.span, "hand-reset draw count must be positive"))?;
    Ok(Some(operation(key, vec![integer_value(count)])))
}
