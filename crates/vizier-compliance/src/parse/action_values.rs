use super::{
    ComplianceError, Cursor, Statement, Token, TokenValue, basic_land_type, color, invalid_at,
    mana_kind, parse_zone_ref, proto, scalar_text, single_alias, single_word, token_alias,
    token_integer, token_string, token_word,
};

pub(super) fn choice_list(
    tokens: &[Token],
    statement: &Statement,
) -> Result<Option<proto::ValueList>, ComplianceError> {
    let (ordered, tokens) = if token_word(tokens.first()) == Some("ordered") {
        (true, &tokens[1..])
    } else {
        (false, tokens)
    };
    if !matches!(tokens.first().map(|token| &token.value), Some(TokenValue::Symbol(value)) if *value == "[")
    {
        return Ok(None);
    }
    if !matches!(tokens.last().map(|token| &token.value), Some(TokenValue::Symbol(value)) if *value == "]")
    {
        return Err(invalid_at(
            &statement.span,
            "choice list requires a closing ]",
        ));
    }
    let mut values = Vec::new();
    for (index, token) in tokens[1..tokens.len() - 1].iter().enumerate() {
        if index % 2 == 1 {
            if !matches!(&token.value, TokenValue::Symbol(value) if *value == ",") {
                return Err(invalid_at(
                    &statement.span,
                    "choice list entries require commas",
                ));
            }
            continue;
        }
        let kind = if let Some(alias) = token_alias(Some(token)) {
            proto::value::Kind::Object(alias.to_owned())
        } else if let Some(player) = token_word(Some(token))
            .filter(|name| name.len() == 1 && name.as_bytes()[0].is_ascii_uppercase())
        {
            proto::value::Kind::Player(player.to_owned())
        } else if let Some(ordinal) = token_integer(Some(token)).filter(|value| *value > 0) {
            proto::value::Kind::Integer(ordinal)
        } else {
            return Err(invalid_at(
                &statement.span,
                "choice list entries must be $aliases, players, or positive ordinals",
            ));
        };
        values.push(proto::Value { kind: Some(kind) });
    }
    if tokens.len() > 2 && tokens.len().is_multiple_of(2) {
        return Err(invalid_at(
            &statement.span,
            "choice list has a trailing comma",
        ));
    }
    Ok(Some(proto::ValueList { values, ordered }))
}

pub(super) fn choice_division(
    tokens: &[Token],
    statement: &Statement,
) -> Result<Option<proto::DivisionValue>, ComplianceError> {
    if token_word(tokens.first()) != Some("division") {
        return Ok(None);
    }
    let body = &tokens[1..];
    if !matches!(
        body.first().map(|token| &token.value),
        Some(TokenValue::Symbol("["))
    ) || !matches!(
        body.last().map(|token| &token.value),
        Some(TokenValue::Symbol("]"))
    ) {
        return Err(invalid_at(
            &statement.span,
            "division choice requires brackets",
        ));
    }
    let entries = &body[1..body.len() - 1];
    if !entries.is_empty() && !(entries.len() + 1).is_multiple_of(4) {
        return Err(invalid_at(
            &statement.span,
            "division choice requires recipient:positive amount pairs",
        ));
    }
    let mut values = Vec::new();
    for entry in entries.chunks(4) {
        let recipient = if let Some(alias) = token_alias(entry.first()) {
            proto::value::Kind::Object(alias.to_owned())
        } else if let Some(player) = token_word(entry.first())
            .filter(|name| name.len() == 1 && name.as_bytes()[0].is_ascii_uppercase())
        {
            proto::value::Kind::Player(player.to_owned())
        } else {
            return Err(invalid_at(
                &statement.span,
                "division recipient must be an object or player",
            ));
        };
        if !matches!(
            entry.get(1).map(|token| &token.value),
            Some(TokenValue::Symbol(":"))
        ) {
            return Err(invalid_at(
                &statement.span,
                "division choice requires a colon",
            ));
        }
        let amount = token_integer(entry.get(2))
            .filter(|amount| *amount > 0)
            .ok_or_else(|| invalid_at(&statement.span, "division amount must be positive"))?;
        if entry.len() == 4
            && !matches!(
                entry.get(3).map(|token| &token.value),
                Some(TokenValue::Symbol(","))
            )
        {
            return Err(invalid_at(
                &statement.span,
                "division choice entries require commas",
            ));
        }
        values.push(proto::DividedValue {
            recipient: Some(proto::Value {
                kind: Some(recipient),
            }),
            amount,
        });
    }
    Ok(Some(proto::DivisionValue { values }))
}

/// The mana that "producing" names: one kind, or each mana of a combination.
pub(super) fn produced_kinds(
    cursor: &mut Cursor<'_>,
) -> Result<Vec<proto::ChoiceValue>, ComplianceError> {
    let mut kinds = vec![activation_mana_kind(cursor)?];
    while matches!(
        cursor.peek_word(),
        Some("white" | "blue" | "black" | "red" | "green")
    ) {
        kinds.push(activation_mana_kind(cursor)?);
    }
    Ok((1..)
        .zip(kinds)
        .map(|(occurrence, kind)| proto::ChoiceValue {
            occurrence,
            label: None,
            value: Some(proto::Value {
                kind: Some(proto::value::Kind::ManaKind(kind.into())),
            }),
        })
        .collect())
}

pub(super) fn activation_mana_kind(
    cursor: &mut Cursor<'_>,
) -> Result<proto::ManaKind, ComplianceError> {
    match cursor.word()? {
        "white" => Ok(proto::ManaKind::White),
        "blue" => Ok(proto::ManaKind::Blue),
        "black" => Ok(proto::ManaKind::Black),
        "red" => Ok(proto::ManaKind::Red),
        "green" => Ok(proto::ManaKind::Green),
        "colorless" => Ok(proto::ManaKind::Colorless),
        _ => Err(invalid_at(
            cursor.span(),
            "activation must produce a producible mana kind",
        )),
    }
}

pub(super) fn variables(
    cursor: &mut Cursor<'_>,
    statement: &Statement,
) -> Result<proto::ChooseVariablesAction, ComplianceError> {
    let mut variables = Vec::new();
    while !cursor.done() {
        let variable = cursor.word()?.to_owned();
        cursor.symbol("=")?;
        let value = cursor.integer()?;
        if !(variable.eq_ignore_ascii_case("x") || variable.eq_ignore_ascii_case("y")) || value < 0
        {
            return Err(invalid_at(
                &statement.span,
                "variable decision supports nonnegative X or Y only",
            ));
        }
        variables.push(proto::VariableChoice { variable, value });
        if !cursor.done() {
            cursor.symbol(",")?;
        }
    }
    Ok(proto::ChooseVariablesAction { variables })
}

pub(super) fn parse_value(
    tokens: &[Token],
    statement: &Statement,
) -> Result<proto::Value, ComplianceError> {
    let kind = if let Some(division) = choice_division(tokens, statement)? {
        proto::value::Kind::Division(division)
    } else if let Some(list) = choice_list(tokens, statement)? {
        proto::value::Kind::List(list)
    } else if let Some(value) = token_integer(tokens.first()).filter(|_| tokens.len() == 1) {
        proto::value::Kind::Integer(value)
    } else if let Some(value) = token_alias(tokens.first()).filter(|_| tokens.len() == 1) {
        proto::value::Kind::Object(value.to_owned())
    } else if let Some(name) = token_string(tokens.first()).filter(|_| tokens.len() == 1) {
        // A card name has spaces and punctuation, so it is quoted.
        proto::value::Kind::RuleKey(name.to_owned())
    } else if tokens.len() == 1 {
        match token_word(tokens.first()) {
            Some("true") => proto::value::Kind::Boolean(true),
            Some("false") => proto::value::Kind::Boolean(false),
            Some(player) if player.len() == 1 && player.as_bytes()[0].is_ascii_uppercase() => {
                proto::value::Kind::Player(player.to_owned())
            }
            Some(value) => proto::value::Kind::RuleKey(value.to_owned()),
            None => return Err(invalid_at(&statement.span, "unsupported scalar value")),
        }
    } else if tokens.len() == 2 {
        match token_word(tokens.first()) {
            Some("color") => {
                proto::value::Kind::Color(color(token_word(tokens.get(1)), statement)?.into())
            }
            Some("mana") => proto::value::Kind::ManaKind(
                mana_kind(token_word(tokens.get(1)), statement)?.into(),
            ),
            Some("player") => {
                proto::value::Kind::Player(single_word(&tokens[1..], statement)?.to_owned())
            }
            Some("object") => {
                proto::value::Kind::Object(single_alias(&tokens[1..], statement)?.to_owned())
            }
            Some("dungeon") => proto::value::Kind::Definition(proto::DefinitionRef {
                kind: Some(proto::definition_ref::Kind::OracleName(
                    scalar_text(&tokens[1..], statement)?.to_owned(),
                )),
            }),
            Some("component") => {
                proto::value::Kind::Component(scalar_text(&tokens[1..], statement)?.to_owned())
            }
            _ => return Err(invalid_at(&statement.span, "unsupported typed value")),
        }
    } else if tokens.len() == 3 {
        match token_word(tokens.first()) {
            Some("basic_land_words") => {
                proto::value::Kind::TextWordSubstitution(proto::TextWordSubstitutionValue {
                    kind: Some(proto::text_word_substitution_value::Kind::BasicLandType(
                        proto::BasicLandTypeWordSubstitution {
                            from: basic_land_type(token_word(tokens.get(1)), statement)?.into(),
                            to: basic_land_type(token_word(tokens.get(2)), statement)?.into(),
                        },
                    )),
                })
            }
            Some("color_words") => {
                proto::value::Kind::TextWordSubstitution(proto::TextWordSubstitutionValue {
                    kind: Some(proto::text_word_substitution_value::Kind::Color(
                        proto::ColorWordSubstitution {
                            from: color(token_word(tokens.get(1)), statement)?.into(),
                            to: color(token_word(tokens.get(2)), statement)?.into(),
                        },
                    )),
                })
            }
            _ if matches!(tokens[1].value, TokenValue::Symbol(".")) => {
                proto::value::Kind::Zone(parse_zone_ref(tokens, statement)?)
            }
            _ => return Err(invalid_at(&statement.span, "unsupported typed value")),
        }
    } else {
        return Err(invalid_at(&statement.span, "unsupported value"));
    };
    Ok(proto::Value { kind: Some(kind) })
}
