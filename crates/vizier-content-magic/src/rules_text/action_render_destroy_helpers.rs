fn permanent_card_type(
    catalog: &DefinitionCatalog,
    permanent_type: PermanentType,
) -> Result<crate::CardTypeId, RulesTextErrorKind> {
    catalog
        .registries
        .card_types
        .id_for(permanent_type.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            super::SemanticTokenKind::CardType,
        ))
}

/// The plural card-type phrase a mass-destruction instruction names, such as
/// "artifacts, creatures, and lands" or "nonwhite enchantments". Each call
/// pluralizes only its own tokens, so callers may append several phrases.
pub(super) fn destroyed_card_types(
    catalog: &DefinitionCatalog,
    permanent_types: &[crate::PermanentType],
    excluded_color: Option<crate::ManaColor>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    if let Some(color) = excluded_color {
        output.text("non");
        output.token(RulesTextToken::Color(color, TermCase::Lowercase));
        output.text(" ");
    }
    let card_types = permanent_types
        .iter()
        .map(|value| permanent_card_type(catalog, *value))
        .collect::<Result<Vec<_>, _>>()?;
    append_card_type_list(&mut output, &card_types, "and");
    let mut tokens = output.finish();
    pluralize_card_types(&mut tokens);
    Ok(tokens)
}

fn pluralize_card_types(tokens: &mut Vec<RulesTextToken>) {
    let mut result = Vec::with_capacity(tokens.len().saturating_mul(2));
    for token in tokens.drain(..) {
        let is_card_type = matches!(token, RulesTextToken::CardType(_, TermCase::Lowercase));
        result.push(token);
        if is_card_type {
            result.push(RulesTextToken::Text("s".to_owned()));
        }
    }
    *tokens = result;
}

fn destroyed_subtypes(
    catalog: &DefinitionCatalog,
    subtypes: &[String],
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    for (index, subtype) in subtypes.iter().enumerate() {
        if index != 0 {
            output.text(if subtypes.len() == 2 {
                " and "
            } else {
                ", and "
            });
        }
        let id = catalog.registries.subtypes.id_for(subtype).ok_or(
            RulesTextErrorKind::MissingSemanticToken(super::SemanticTokenKind::Subtype),
        )?;
        output.token(RulesTextToken::Subtype(id, TermCase::Canonical));
        output.text("s");
    }
    Ok(output.finish())
}
