fn trigger(ability: &AbilityDefinition) -> Result<&crate::TriggerDefinition, RulesTextErrorKind> {
    ability
        .trigger
        .as_deref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "triggered registered contract",
        ))
}

fn render_source_blocks_combat_prevention(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    if trigger.event != TriggerEventKind::BecomesBlocking
        || trigger.subject != crate::TriggerSubject::Source
        || trigger.step.is_some()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-block combat prevention trigger",
        ));
    }
    let [_] = decoder(catalog, ability)?.unique_action(ActionKind::CreateObjectCombatDamagePrevention)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-block combat prevention target",
        ));
    };
    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(super::fragments::object_subject(catalog, face, false));
    output.text(
        " blocks, prevent all combat damage that would be dealt to and dealt by it this turn.",
    );
    Ok(output.finish())
}

fn decoder<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<ProgramDecoder<'a>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "trigger contract resolution program",
        ))?;
    ProgramDecoder::new(program)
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
            "registered trigger contract resolution program",
        ))
}

fn number(value: i64) -> RulesTextToken {
    number_expr(crate::NumberExpr::Constant(value))
}

fn number_expr(expression: crate::NumberExpr) -> RulesTextToken {
    RulesTextToken::Number(NumberToken {
        expression,
        style: NumberStyle::Digits,
    })
}
