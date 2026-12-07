fn render_untap_maximum(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    permanent_type: PermanentType,
    maximum: u16,
    source_tap_condition: SourceTapCondition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let card_type = catalog
        .registries
        .card_types
        .id_for(permanent_type.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            super::SemanticTokenKind::CardType,
        ))?;
    let mut output = TokenBuilder::default();
    if source_tap_condition != SourceTapCondition::Any {
        output.text("As long as ");
        output.extend(object_subject(catalog, face, false));
        output.text(match source_tap_condition {
            SourceTapCondition::Tapped => " is tapped, ",
            SourceTapCondition::Untapped => " is untapped, ",
            SourceTapCondition::Any => unreachable!(),
        });
    }
    output.text(if source_tap_condition == SourceTapCondition::Any {
        "Players can't untap more than "
    } else {
        "players can't untap more than "
    });
    output.token(number(i64::from(maximum), NumberStyle::Word));
    output.text(" ");
    output.token(RulesTextToken::CardType(card_type, TermCase::Lowercase));
    if maximum != 1 {
        output.text("s");
    }
    output.text(" during their untap steps.");
    Ok(output.finish())
}

