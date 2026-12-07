use super::{
    ComplianceError, Statement, boolean_value, color, color_value, invalid_at, keyword_value,
    proto, rule_key_value, subtype_value, token_word,
};

pub(super) fn append(
    ability: &Statement,
    operands: &mut Vec<proto::Value>,
) -> Result<(), ComplianceError> {
    let head = &ability.head;
    let mut index = 6;
    while index < head.len() {
        match token_word(head.get(index)) {
            Some("color") if index + 1 < head.len() => {
                operands.extend([
                    rule_key_value("color"),
                    color_value(color(token_word(head.get(index + 1)), ability)?),
                ]);
                index += 2;
            }
            Some("controller") if token_word(head.get(index + 1)) == Some("source_controller") => {
                operands.extend([
                    rule_key_value("controller"),
                    rule_key_value("source_controller"),
                ]);
                index += 2;
            }
            Some("untapped") => {
                operands.extend([rule_key_value("tapped"), boolean_value(false)]);
                index += 1;
            }
            Some("tapped") => {
                operands.extend([rule_key_value("tapped"), boolean_value(true)]);
                index += 1;
            }
            Some("attacking") => {
                operands.extend([rule_key_value("attacking"), boolean_value(true)]);
                index += 1;
            }
            Some("source_only") => {
                operands.extend([rule_key_value("source_only"), boolean_value(true)]);
                index += 1;
            }
            Some("subtype") if index + 1 < head.len() => {
                let subtype = token_word(head.get(index + 1))
                    .ok_or_else(|| invalid_at(&ability.span, "static subtype is required"))?;
                operands.extend([rule_key_value("subtype"), subtype_value(subtype.to_owned())]);
                index += 2;
            }
            Some("supertype") if index + 1 < head.len() => {
                let supertype = token_word(head.get(index + 1))
                    .ok_or_else(|| invalid_at(&ability.span, "static supertype is required"))?;
                operands.extend([rule_key_value("supertype"), rule_key_value(supertype)]);
                index += 2;
            }
            Some("exclude_source") => {
                operands.extend([rule_key_value("exclude_source"), boolean_value(true)]);
                index += 1;
            }
            Some("grant_keyword") if index + 1 < head.len() => {
                let keyword = token_word(head.get(index + 1)).ok_or_else(|| {
                    invalid_at(&ability.span, "static granted keyword is required")
                })?;
                operands.extend([
                    rule_key_value("grant_keyword"),
                    keyword_value(keyword.to_owned()),
                ]);
                index += 2;
            }
            _ => {
                return Err(invalid_at(
                    &ability.span,
                    "unsupported static selector qualifier",
                ));
            }
        }
    }
    Ok(())
}
