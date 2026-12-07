use super::{
    ComplianceError, Statement, invalid_at, operation, rule_key_value, subtype_value, token_word,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

pub(super) fn parse_activated(
    ability: &Statement,
) -> Result<proto::TypedOperation, ComplianceError> {
    if ability.head.len() != 5
        || token_word(ability.head.get(2)) != Some("target")
        || token_word(ability.head.get(3)) != Some("land")
    {
        return Err(invalid_at(
            &ability.span,
            "source-bounded land type requires target land and a basic land type",
        ));
    }
    let land_type = token_word(ability.head.get(4))
        .ok_or_else(|| invalid_at(&ability.span, "source-bounded land type is required"))?;
    Ok(operation(
        "set_basic_land_type_until_source_leaves",
        vec![
            rule_key_value("target"),
            rule_key_value("land"),
            subtype_value(land_type.to_owned()),
        ],
    ))
}
