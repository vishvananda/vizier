fn render_remove_all_abilities(
    catalog: &DefinitionCatalog,
    contribution: Option<&StaticContribution>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    let (subject, singular) =
        static_subject(catalog, contribution.map(|value| &value.selector), true)?;
    output.extend(subject);
    output.text(if singular {
        " loses all abilities."
    } else {
        " lose all abilities."
    });
    Ok(output.finish())
}
