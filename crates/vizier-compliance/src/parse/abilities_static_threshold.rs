use super::{
    ComplianceError, Statement, ability_definition, integer_value, keyword_value, operation,
};
use crate::parse::{invalid_at, proto, token_integer, token_word};

pub(super) fn parse(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if token_word(head.get(1)) != Some("graveyard_count_modifier") {
        return Ok(None);
    }
    let [_, _, count, power, toughness, rest @ ..] = head.as_slice() else {
        return Err(invalid_at(
            &ability.span,
            "graveyard modifier needs count, power and toughness",
        ));
    };
    let (count, power, toughness) = [count, power, toughness]
        .map(|token| {
            token_integer(Some(token)).ok_or_else(|| {
                invalid_at(&ability.span, "graveyard modifier needs integer operands")
            })
        })
        .into_iter()
        .collect::<Result<Vec<_>, _>>()
        .map(|values| (values[0], values[1], values[2]))?;
    let mut operands = vec![
        integer_value(count),
        integer_value(power),
        integer_value(toughness),
    ];
    match rest {
        [] => {}
        [grant, keyword] if token_word(Some(grant)) == Some("grant_keyword") => {
            let keyword = token_word(Some(keyword))
                .ok_or_else(|| invalid_at(&ability.span, "keyword required"))?;
            operands.push(keyword_value(keyword.to_owned()));
        }
        _ => {
            return Err(invalid_at(
                &ability.span,
                "invalid graveyard modifier keyword",
            ));
        }
    }
    Ok(Some(ability_definition(
        format!("static_{ordinal}"),
        proto::AbilityKind::Static,
        Vec::new(),
        vec![operation("static_graveyard_count_modifier", operands)],
    )))
}
