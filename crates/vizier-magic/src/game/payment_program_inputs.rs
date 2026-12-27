pub(super) fn mana_program_inputs(
    program: &vizier_rules::Program,
    controller: PlayerId,
    activation: ManaAbilityActivation,
    choices: &[vizier_content_magic::ManaKind],
    counters: Option<i64>,
) -> Option<Vec<RuntimeValue>> {
    let selected_kind = match (choices.is_empty(), activation.mana_kind) {
        (true, None) => None,
        (false, Some(kind))
            if choices
                .iter()
                .copied()
                .map(content_mana_kind)
                .any(|choice| choice == kind.program_kind()) =>
        {
            Some(mana_kind_tag(kind.program_kind()))
        }
        _ => return None,
    };
    let mut inputs = Vec::with_capacity(program.parameters.len());
    // The named color comes before the number of removed counters.
    let mut numbers = selected_kind.into_iter().chain(counters);
    for (index, parameter) in program.parameters.iter().enumerate() {
        match parameter.value_type {
            vizier_rules::ValueType::Player => inputs.push(RuntimeValue::Player(controller)),
            vizier_rules::ValueType::Int => {
                inputs.push(RuntimeValue::Int(numbers.next()?));
            }
            vizier_rules::ValueType::Target => inputs.push(RuntimeValue::Target(
                crate::state::TargetRef::Object(activation.source),
            )),
            vizier_rules::ValueType::Object => inputs.push(RuntimeValue::Object(
                crate::state::ObjectReference::Live(activation.source),
            )),
            vizier_rules::ValueType::Ability if index + 1 == program.parameters.len() => {}
            _ => return None,
        }
    }
    Some(inputs)
}

pub(super) fn payment_protected_sources(choices: &StackChoices) -> Vec<ObjectId> {
    choices
        .targets()
        .filter_map(|target| match target {
            crate::state::TargetRef::Object(object) => Some(*object),
            crate::state::TargetRef::Player(_) | crate::state::TargetRef::Team(_) => None,
        })
        .chain(
            choices
                .splices()
                .iter()
                .filter_map(|text| text.announcement_source),
        )
        .collect()
}

const fn content_mana_kind(value: vizier_content_magic::ManaKind) -> crate::state::ManaKind {
    match value {
        vizier_content_magic::ManaKind::White => crate::state::ManaKind::White,
        vizier_content_magic::ManaKind::Blue => crate::state::ManaKind::Blue,
        vizier_content_magic::ManaKind::Black => crate::state::ManaKind::Black,
        vizier_content_magic::ManaKind::Red => crate::state::ManaKind::Red,
        vizier_content_magic::ManaKind::Green => crate::state::ManaKind::Green,
        vizier_content_magic::ManaKind::Colorless => crate::state::ManaKind::Colorless,
    }
}

pub(super) const fn mana_kind_tag(value: crate::state::ManaKind) -> i64 {
    match value {
        crate::state::ManaKind::White => 0,
        crate::state::ManaKind::Blue => 1,
        crate::state::ManaKind::Black => 2,
        crate::state::ManaKind::Red => 3,
        crate::state::ManaKind::Green => 4,
        crate::state::ManaKind::Colorless => 5,
    }
}
