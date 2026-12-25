fn render_untap_maximum(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    permanents: crate::UntapLimited,
    players: crate::StaticPlayerReference,
    maximum: u16,
    source_tap_condition: SourceTapCondition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let card_type = permanents
        .permanent_type
        .map(|permanent_type| {
            catalog
                .registries
                .card_types
                .id_for(permanent_type.oracle_name())
                .ok_or(RulesTextErrorKind::MissingSemanticToken(
                    super::SemanticTokenKind::CardType,
                ))
        })
        .transpose()?;
    let (who, whose) = match players {
        crate::StaticPlayerReference::EachPlayer => ("Players", " during their untap steps."),
        crate::StaticPlayerReference::Opponents => {
            ("Your opponents", " during their untap steps.")
        }
        crate::StaticPlayerReference::SourceController => ("You", " during your untap step."),
        crate::StaticPlayerReference::ChosenPlayer => {
            ("The chosen player", " during their untap step.")
        }
    };
    let mut output = TokenBuilder::default();
    if source_tap_condition == SourceTapCondition::Any {
        output.text(who);
    } else {
        output.text("As long as ");
        output.extend(object_subject(catalog, face, false));
        output.text(match source_tap_condition {
            SourceTapCondition::Tapped => " is tapped, ",
            SourceTapCondition::Untapped => " is untapped, ",
            SourceTapCondition::Any => unreachable!(),
        });
        output.text(match players {
            crate::StaticPlayerReference::EachPlayer => "players",
            crate::StaticPlayerReference::Opponents => "your opponents",
            crate::StaticPlayerReference::SourceController => "you",
            crate::StaticPlayerReference::ChosenPlayer => "the chosen player",
        });
    }
    output.text(" can't untap more than ");
    output.token(number(i64::from(maximum), NumberStyle::Word));
    output.text(" ");
    if permanents.nonbasic {
        output.text("nonbasic ");
    }
    if let Some(card_type) = card_type {
        output.token(RulesTextToken::CardType(card_type, TermCase::Lowercase));
    } else {
        output.text("permanent");
    }
    if maximum != 1 {
        output.text("s");
    }
    output.text(whose);
    Ok(output.finish())
}
