fn append_card_count(output: &mut TokenBuilder, count: i64) {
    if count == 1 {
        output.text("a card");
    } else {
        output.token(number(NumberExpr::Constant(count), NumberStyle::Word));
        output.text(" cards");
    }
}

pub(super) fn render_random_discard_then_draw(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution_program(catalog, ability)?;
    let decoder = ProgramDecoder::new(program)?;
    let [player, discard] = decoder.unique_action(ActionKind::DiscardRandom)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "random-discard-then-draw action",
        ));
    };
    decoder.require_player_parameter(*player)?;
    if decoder.integer(*discard)? != 1 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one random discarded card",
        ));
    }
    let [draw_player, draw] = decoder.unique_proposal(ProposalKind::Draw)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "random-discard-then-draw proposal",
        ));
    };
    if draw_player != player || decoder.integer(*draw)? != 2 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "two cards drawn by the activating player",
        ));
    }
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.text("Discard a card at random, then draw two cards.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}
