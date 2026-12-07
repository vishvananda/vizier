use super::{
    Statement, card_type_value, invalid_at, operation, proto, rule_key_value, subtype_value,
    token_word,
};
use crate::ComplianceError;

pub(super) fn parse(ability: &Statement) -> Result<proto::TypedOperation, ComplianceError> {
    let operands = match (
        token_word(ability.head.get(2)),
        token_word(ability.head.get(3)),
    ) {
        (Some("subtype"), Some(subtype)) if ability.head.len() == 4 => {
            vec![subtype_value(subtype.to_owned())]
        }
        (Some("card_type"), Some(card_type)) if ability.head.len() == 4 => {
            vec![card_type_value(card_type.to_owned())]
        }
        (Some("basic_land"), None) if ability.head.len() == 3 => {
            vec![rule_key_value("basic_land")]
        }
        _ => return Err(invalid_at(&ability.span, "typecycling searched type")),
    };
    Ok(operation("typecycling", operands))
}
