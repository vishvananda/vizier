fn render_block_power_restriction_unless_paid(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    minimum_power: i64,
    generic_cost: u32,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.extend(object_subject(catalog, face, true));
    output.text(" can't block creatures with power ");
    output.token(number(minimum_power, NumberStyle::Digits));
    output.text(" or greater unless you pay {");
    output.token(number(i64::from(generic_cost), NumberStyle::Digits));
    output.text("}.");
    output.finish()
}

fn render_other_creatures_restriction(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    action: &str,
    verb: &str,
    minimum: u16,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.extend(object_subject(catalog, face, true));
    output.text(format!(" can't {action} unless at least "));
    output.token(number(i64::from(minimum), NumberStyle::Word));
    output.text(format!(" other creatures {verb}."));
    output.finish()
}
const HASTE_UNLESS_ENTERED_THIS_TURN: &str =
    " can attack as though it had haste unless it entered this turn.";

fn render_haste_unless_entered(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
) -> Vec<RulesTextToken> {
    render_source_rule(catalog, face, HASTE_UNLESS_ENTERED_THIS_TURN)
}

fn render_land_attack_restriction(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    land_type: BasicLandType,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let subtype = catalog
        .registries
        .subtypes
        .id_for(land_type.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            super::SemanticTokenKind::Subtype,
        ))?;
    let mut output = TokenBuilder::default();
    output.extend(object_subject(catalog, face, true));
    output.text(" can't attack unless defending player controls ");
    output.text(if land_type == BasicLandType::Island {
        "an "
    } else {
        "a "
    });
    output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
    output.text(".");
    Ok(output.finish())
}
