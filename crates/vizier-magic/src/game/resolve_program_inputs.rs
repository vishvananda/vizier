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
    let mut own = GroupReads::new(program, ability, choices);
    program
        .parameters
        .iter()
        .map(|parameter| match parameter.value_type {
            ValueType::Player | ValueType::Target if let Some(target) = own.next(*parameter) => {
                // The flat order still moves past this target.
                targets.next();
                group_input(parameter.value_type, target, controller)
            }
            ValueType::Player
                if !super::trigger_parameter_role::is_validated_target(program, *parameter)
                    && (reads_player_group(program, ability)
                        || own.has_read()
                        || !matches!(targets.peek(), Some(TargetRef::Player(_)))) =>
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

/// A group of player targets binds no parameter. The program reads its members
/// through the selector, so an unvalidated player is the controller.
pub(super) fn reads_player_group(
    program: &vizier_rules::Program,
    ability: &vizier_content_magic::AbilityDefinition,
) -> bool {
    ability.targets.iter().any(|group| {
        let predicate = group.predicate.individual();
        matches!(
            *predicate,
            vizier_content_magic::TargetPredicate::Player
                | vizier_content_magic::TargetPredicate::OpponentPlayer
        ) && (group.minimum, group.maximum) != (1, 1)
    }) && program.operations.iter().any(|operation| {
        matches!(
            operation,
            vizier_rules::Operation::Select {
                selector: vizier_rules::SelectorKind::LegalTargetsInGroup,
                ..
            }
        )
    })
}

/// The input of a parameter that reads its own target group. A player
/// parameter whose group has no other target is the controller.
pub(super) fn group_input(
    value_type: ValueType,
    target: Option<TargetRef>,
    controller: PlayerId,
) -> Option<RuntimeValue> {
    if value_type == ValueType::Target {
        return target.map(RuntimeValue::Target);
    }
    match target {
        Some(TargetRef::Player(player)) => Some(RuntimeValue::Player(player)),
        Some(TargetRef::Object(_) | TargetRef::Team(_)) => None,
        None => Some(RuntimeValue::Player(controller)),
    }
}

/// Whether a parameter of an ability takes its input from its own group. A
/// group with no other target gives nothing to a target parameter. That
/// parameter then takes the value that an ability without a target has, and
/// the validation of the group leaves it out (rule 608.2b).
pub(super) fn has_input(value_type: ValueType, target: Option<&TargetRef>) -> bool {
    target.is_some() || value_type == ValueType::Player
}

/// A group of targets binds no parameter, so a parameter of a later slot
/// reads the group that validates it (rule 601.2c). An ability whose groups
/// each have one target reads them in order.
pub(super) struct GroupReads<'a> {
    program: &'a vizier_rules::Program,
    choices: &'a StackChoices,
    grouped: bool,
    read: std::collections::BTreeMap<u32, usize>,
}

impl<'a> GroupReads<'a> {
    pub(super) fn new(
        program: &'a vizier_rules::Program,
        ability: &vizier_content_magic::AbilityDefinition,
        choices: &'a StackChoices,
    ) -> Self {
        Self {
            program,
            choices,
            grouped: ability
                .targets
                .iter()
                .any(|group| (group.minimum, group.maximum) != (1, 1)),
            read: std::collections::BTreeMap::new(),
        }
    }

    /// Whether a parameter has read its own group. The program then validates
    /// its targets, so a later player parameter that it does not validate is
    /// no target: a group before it can leave the flat order behind.
    pub(super) fn has_read(&self) -> bool {
        !self.read.is_empty()
    }

    /// The target of the parameter's own group, or `None` for a parameter
    /// that no group of this announcement validates.
    #[expect(
        clippy::option_option,
        reason = "no group, a group without another target, or a target"
    )]
    pub(super) fn next(&mut self, parameter: vizier_rules::Register) -> Option<Option<TargetRef>> {
        if !self.grouped {
            return None;
        }
        let spec = vizier_rules::validated_target_spec(self.program, parameter)?;
        let group = self
            .choices
            .target_groups
            .iter()
            .find(|group| group.restriction.0 == spec)?;
        let index = self.read.entry(spec).or_default();
        let target = group.targets.get(*index).cloned();
        *index += 1;
        Some(target)
    }
}
