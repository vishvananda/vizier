pub(super) fn render_counter_threshold_trigger(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "counter threshold trigger definition",
        ))?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-controller upkeep counter threshold trigger",
        ));
    }
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let change = decoder.counter_change()?;
    if change.amount != Some(NumberExpr::Constant(1)) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one counter threshold change",
        ));
    }
    let threshold_register = decoder
        .program
        .operations
        .iter()
        .find_map(|operation| match operation {
            Operation::CompareInt {
                right,
                comparison: IntegerComparison::GreaterThanOrEqual,
                ..
            } => Some(*right),
            _ => None,
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "counter threshold comparison",
        ))?;
    let threshold = decoder.integer(threshold_register)?;
    let destroy_inputs = decoder
        .program
        .operations
        .iter()
        .find_map(|operation| {
            let Operation::If {
                then_operations, ..
            } = operation
            else {
                return None;
            };
            then_operations.iter().find_map(|nested| match nested {
                Operation::ApplyAction {
                    kind: ActionKind::DestroyObject,
                    inputs,
                    continuation_slot: None,
                    item_bound: 1,
                } => Some(inputs.as_slice()),
                _ => None,
            })
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "source destruction action",
        ))?;
    let [source, regeneration] = destroy_inputs else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source destruction action",
        ));
    };
    let [source_parameter] = decoder.program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source counter threshold parameter",
        ));
    };
    if *source != *source_parameter
        || source_parameter.value_type != ValueType::Target
        || !decoder.boolean(*regeneration)?
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source counter threshold destruction",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, put ");
    output.text(counter_indefinite_article(change.counter));
    output.token(RulesTextToken::Counter(change.counter));
    output.text(" on ");
    output.extend(object_subject(catalog, face, false));
    output.text(". Then destroy ");
    output.extend(object_subject(catalog, face, false));
    output.text(" if it has ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(threshold),
        style: NumberStyle::Word,
    }));
    output.text(" or more ");
    output.token(RulesTextToken::Counter(change.counter));
    output.text("s on it.");
    Ok(output.finish())
}

