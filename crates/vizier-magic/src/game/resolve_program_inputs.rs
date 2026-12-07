pub(super) fn spell_program_inputs(
    program: &vizier_rules::Program,
    ability: &vizier_content_magic::AbilityDefinition,
    choices: &StackChoices,
    controller: PlayerId,
) -> Option<Vec<RuntimeValue>> {
    spell_program_inputs_inner(program, ability, choices, controller, None)
}

pub(super) fn spell_program_inputs_for_source(
    program: &vizier_rules::Program,
    ability: &vizier_content_magic::AbilityDefinition,
    choices: &StackChoices,
    controller: PlayerId,
    source: &ObjectReference,
) -> Option<Vec<RuntimeValue>> {
    spell_program_inputs_inner(program, ability, choices, controller, Some(source))
}

fn spell_program_inputs_inner(
    program: &vizier_rules::Program,
    ability: &vizier_content_magic::AbilityDefinition,
    choices: &StackChoices,
    controller: PlayerId,
    source: Option<&ObjectReference>,
) -> Option<Vec<RuntimeValue>> {
    if matches!(
        vizier_rules::top_exile_play(program),
        Some(vizier_rules::TopExilePlay::FreerunningTimed { .. })
    ) {
        if !ability.targets.is_empty() {
            return None;
        }
        let paid = choices.freerunning == crate::state::FreerunningCost::Paid;
        let x = if paid {
            choices.variables.get(&crate::state::VariableId(0))?.get()
        } else {
            0
        };
        return Some(vec![
            RuntimeValue::Player(controller),
            RuntimeValue::Bool(paid),
            RuntimeValue::Int(x),
        ]);
    }
    let mut targets = choices.targets().cloned().peekable();
    let mut variables = choices.variables.values();
    let mut objects = choices.ordered_objects.iter();
    let object_set = RuntimeValue::ObjectSet(choices.ordered_objects.clone());
    let mut definitions = ability.token_definitions.iter().copied();
    program
        .parameters
        .iter()
        .map(|parameter| match parameter.value_type {
            ValueType::Player
                if !super::trigger_parameter_role::is_validated_target(program, *parameter)
                    && !matches!(targets.peek(), Some(TargetRef::Player(_))) =>
            {
                Some(RuntimeValue::Player(controller))
            }
            ValueType::Player => match targets.next() {
                Some(TargetRef::Player(player)) => Some(RuntimeValue::Player(player)),
                Some(TargetRef::Object(_) | TargetRef::Team(_)) => None,
                None => Some(RuntimeValue::Player(controller)),
            },
            ValueType::Target => targets.next().map(RuntimeValue::Target).or_else(|| {
                if ability.targets.is_empty() {
                    source.and_then(|source| match source {
                        ObjectReference::Live(object) => {
                            Some(RuntimeValue::Target(TargetRef::Object(*object)))
                        }
                        ObjectReference::LastKnown(_) => None,
                    })
                } else {
                    None
                }
            }),
            ValueType::Int => variables.next().map(|value| RuntimeValue::Int(value.get())),
            ValueType::Object
                if crate::game::meld::source_parameter(program) == Some(*parameter) =>
            {
                source.cloned().map(RuntimeValue::Object)
            }
            ValueType::Object => objects
                .next()
                .cloned()
                .map(RuntimeValue::Object)
                .or_else(|| source.cloned().map(RuntimeValue::Object)),
            ValueType::ObjectSet => Some(object_set.clone()),
            ValueType::Ability => Some(RuntimeValue::Ability(ability.id)),
            ValueType::Definition => definitions.next().map(RuntimeValue::TokenDefinition),
            _ => None,
        })
        .collect()
}
