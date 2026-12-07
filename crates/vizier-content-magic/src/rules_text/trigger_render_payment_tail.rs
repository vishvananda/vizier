fn append_unless_payment(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    cost: crate::CostExprId,
    effect: ResolutionEffect,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    source_was_just_named: bool,
) -> Result<(), RulesTextErrorKind> {
    output.text(", ");
    append_effect(
        output,
        catalog,
        face,
        ability,
        effect,
        false,
        source_was_just_named,
    )?;
    output.text(" unless you pay ");
    output.extend(mana_cost_tokens(catalog, cost)?);
    output.text(".");
    Ok(())
}

pub(super) fn number(expression: NumberExpr) -> RulesTextToken {
    RulesTextToken::Number(NumberToken {
        expression,
        style: NumberStyle::Digits,
    })
}

fn resolution_program<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<&'a vizier_rules::Program, RulesTextErrorKind> {
    ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "trigger resolution program",
        ))
}
