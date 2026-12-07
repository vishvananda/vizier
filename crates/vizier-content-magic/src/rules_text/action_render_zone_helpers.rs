fn is_own_step_or_death(trigger: &crate::TriggerDefinition) -> bool {
    matches!(trigger.event, TriggerEventKind::ZoneChange)
        && trigger.subject == TriggerSubject::Source
        && trigger.from_zone == Some(AbilityZone::Battlefield)
        && trigger.to_zone == Some(AbilityZone::Graveyard)
        || matches!(trigger.event, TriggerEventKind::StepOrPhase)
            && trigger.step == Some(crate::TriggerStep::Upkeep)
            && trigger.controller_scope == TriggerControllerScope::SourceController
}

fn append_bounded_zone_return(
    catalog: &DefinitionCatalog,
    output: &mut TokenBuilder,
    card_types: &[crate::CardTypeId],
    zone: AbilityZone,
    maximum_mana_value: u32,
) {
    if !card_types.is_empty() {
        append_permanent_types_phrase(catalog, output, card_types);
        output.text(" ");
    }
    output.text("card with mana value ");
    output.token(number(i64::from(maximum_mana_value), NumberStyle::Digits));
    output.text(" or less from your ");
    output.token(RulesTextToken::Zone(zone));
}

const fn destination_phrase(destination: AbilityZone) -> &'static str {
    match destination {
        AbilityZone::Battlefield => " to the battlefield",
        AbilityZone::Hand => " to its owner's hand",
        AbilityZone::Graveyard => " to its owner's graveyard",
        AbilityZone::Exile => " to exile",
        AbilityZone::Library => " to its owner's library",
        AbilityZone::Stack => " to the stack",
        AbilityZone::Command => " to the command zone",
        AbilityZone::Ante => " to the ante",
        AbilityZone::Any | AbilityZone::Sideboard => " to its destination zone",
    }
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
            "registered resolution program",
        ))
}
