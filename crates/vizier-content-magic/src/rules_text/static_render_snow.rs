fn render_attached_snow_land_power_toughness() -> Vec<RulesTextToken> {
    vec![RulesTextToken::Text(
        "Enchanted creature gets -X/-Y. If that creature is attacking, X is the number of snow lands defending player controls. Otherwise, X is the number of snow lands its controller controls. Y is equal to X or to enchanted creature's toughness minus 1, whichever is smaller."
            .to_owned(),
    )]
}

fn render_snow_land_block_restriction(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    minimum_power: i64,
) -> Vec<RulesTextToken> {
    render_source_rule(
        catalog,
        face,
        &format!(
            " can't be blocked by creatures with power {minimum_power} or greater as long as defending player controls a snow land."
        ),
    )
}

fn render_attached_rule(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
    suffix: &str,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if suffix == " must be blocked by all creatures able to do so." {
        let text = if selector
            .is_some_and(|selector| selector.object_relation == crate::StaticObjectRelation::Source)
        {
            "All creatures able to block this creature do so."
        } else {
            "All creatures able to block enchanted creature do so."
        };
        return Ok(vec![RulesTextToken::Text(text.to_owned())]);
    }
    let (subject, _) = static_subject(catalog, selector, true)?;
    let mut output = TokenBuilder::default();
    output.extend(subject);
    output.text(suffix);
    Ok(output.finish())
}
