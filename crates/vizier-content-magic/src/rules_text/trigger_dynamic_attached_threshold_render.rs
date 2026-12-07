use super::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, NumberExpr, NumberStyle, NumberToken,
    RulesTextErrorKind, RulesTextToken, TokenBuilder, TriggerEventKind, TriggerSubject,
    counter_indefinite_article, resolution_program,
};

pub(crate) fn render_attached_counter_threshold_trigger(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached counter threshold trigger definition",
        ))?;
    if trigger.event != TriggerEventKind::AttackersDeclared
        || trigger.subject != TriggerSubject::AttachedObject
        || trigger.object_filter.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached attack trigger",
        ));
    }
    let program = resolution_program(catalog, ability)?;
    let threshold = crate::attached_counter_threshold::decode(program).ok_or(
        RulesTextErrorKind::InvalidProgramShape("counter placement then threshold sacrifice"),
    )?;
    let mut output = TokenBuilder::default();
    output.text("Whenever enchanted creature attacks, put ");
    output.text(counter_indefinite_article(
        crate::CounterKind::PlusOnePlusOne,
    ));
    output.token(RulesTextToken::Counter(crate::CounterKind::PlusOnePlusOne));
    output.text(" on it. Then if it has ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(i64::from(threshold)),
        style: NumberStyle::Word,
    }));
    output.text(" or more ");
    output.token(RulesTextToken::Counter(crate::CounterKind::PlusOnePlusOne));
    output.text("s on it, sacrifice this Aura.");
    Ok(output.finish())
}
