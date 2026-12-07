use super::{
    ComplianceError, Statement, card_type_value, integer_value, invalid_at, operation, proto,
    token_integer, token_word,
};

const TRANSFER: &str =
    "gain_life_then_damage_controller_creature_equal_to_controller_damage_this_turn";
const FILTERED_LIFE: &str = "gain_life_equal_to_damage_by_permanent_type_this_turn";

pub(super) fn parse(ability: &Statement) -> Result<Option<proto::TypedOperation>, ComplianceError> {
    if token_word(ability.head.get(1)) == Some(TRANSFER) && ability.head.len() == 2 {
        return Ok(Some(operation(TRANSFER, Vec::new())));
    }
    if token_word(ability.head.get(1)) != Some("gain_life")
        || ability.head.len() != 6
        || token_word(ability.head.get(2)) != Some("damage_this_turn_by")
        || token_word(ability.head.get(4)) != Some("times")
    {
        return Ok(None);
    }
    let permanent_type = token_word(ability.head.get(3)).ok_or_else(|| {
        invalid_at(
            &ability.span,
            "filtered turn damage requires a permanent type",
        )
    })?;
    let multiplier = token_integer(ability.head.get(5))
        .filter(|value| *value > 0)
        .ok_or_else(|| {
            invalid_at(
                &ability.span,
                "filtered turn damage multiplier must be positive",
            )
        })?;
    Ok(Some(operation(
        FILTERED_LIFE,
        vec![
            card_type_value(permanent_type.to_owned()),
            integer_value(multiplier),
        ],
    )))
}
