fn evaluate_sacrifice_set(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [objects] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::BatchSacrifice,
        ));
    };
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::BatchSacrifice {
            objects: object_set_value(registers, objects.index)?.to_vec(),
        },
    ));
    Ok(())
}
fn evaluate_object_selection(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    if kind == ActionKind::BindLibrarySelection
        && vizier_rules::library_sight::searches_zones(inputs)
    {
        return evaluate_zone_search(inputs, registers, item_bound, effects);
    }
    let mut by_chance = false;
    let mut test = None;
    let (player, objects, count, require_count, ordered, owner) = match (kind, inputs) {
        (
            ActionKind::ObjectSelection | ActionKind::BindLibrarySelection,
            [player, objects, count],
        ) => (
            *player,
            *objects,
            *count,
            kind == ActionKind::ObjectSelection,
            false,
            *player,
        ),
        (ActionKind::ObjectSelection, [player, objects, count, require_count]) => (
            *player,
            *objects,
            *count,
            bool_value(registers, require_count.index)?,
            false,
            *player,
        ),
        (ActionKind::ObjectSelection, [player, objects, count, require_count, chance]) => {
            by_chance = bool_value(registers, chance.index)?;
            (
                *player,
                *objects,
                *count,
                bool_value(registers, require_count.index)?,
                false,
                *player,
            )
        }
        (
            ActionKind::ObjectSelection,
            [
                player,
                objects,
                count,
                require_count,
                code,
                bound,
                groups @ ..,
            ],
        ) if code.value_type == ValueType::Int => {
            test = Some(set_test(registers, kind, *code, *bound, groups)?);
            (
                *player,
                *objects,
                *count,
                bool_value(registers, require_count.index)?,
                false,
                *player,
            )
        }
        (
            ActionKind::BindLibrarySelection,
            [
                player,
                objects,
                count,
                require_count,
                ordered,
                owner,
                tail @ ..,
            ],
        ) if tail.len() != 1 => {
            if let [code, bound, groups @ ..] = tail {
                test = Some(set_test(registers, kind, *code, *bound, groups)?);
            }
            (
                *player,
                *objects,
                *count,
                bool_value(registers, require_count.index)?,
                bool_value(registers, ordered.index)?,
                *owner,
            )
        }
        _ => return Err(EvaluationError::UnsupportedAction(kind)),
    };
    let count = int_value(registers, count.index)?;
    let library_search = kind == ActionKind::BindLibrarySelection;
    let count = if library_search {
        count.clamp(0, i64::from(item_bound))
    } else {
        count
    };
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::ObjectSelection {
            player: player_value(registers, player.index)?,
            objects: object_set_value(registers, objects.index)?.to_vec(),
            count,
            library_owner: library_search
                .then(|| player_value(registers, owner.index))
                .transpose()?,
            policy: vizier_rules::LibrarySelectionPolicy {
                require_count,
                ordered,
            },
            by_chance,
            test,
            search: false,
        },
    ));
    Ok(())
}
/// One search of several zones of one player (rule 701.23). The library
/// cards are among the candidates only when the searcher looks through the
/// library. A card must be found only when a public zone holds one (rule
/// 701.23b).
fn evaluate_zone_search(
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [
        player,
        shown,
        count,
        required,
        ordered,
        owner,
        library,
        include,
    ] = inputs
    else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::BindLibrarySelection,
        ));
    };
    let mut objects = object_set_value(registers, shown.index)?.to_vec();
    let require_count = bool_value(registers, required.index)? && !objects.is_empty();
    if bool_value(registers, include.index)? {
        objects.extend_from_slice(object_set_value(registers, library.index)?);
    }
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::ObjectSelection {
            player: player_value(registers, player.index)?,
            objects,
            count: int_value(registers, count.index)?.clamp(0, i64::from(item_bound)),
            library_owner: Some(player_value(registers, owner.index)?),
            policy: vizier_rules::LibrarySelectionPolicy {
                require_count,
                ordered: bool_value(registers, ordered.index)?,
            },
            by_chance: false,
            test: None,
            search: bool_value(registers, include.index)?,
        },
    ));
    Ok(())
}

fn set_test(
    registers: &RegisterFile,
    kind: ActionKind,
    code: Register,
    bound: Register,
    groups: &[Register],
) -> Result<crate::state::SelectionTest, EvaluationError> {
    use crate::state::SelectionTest;
    use vizier_rules::SelectionSetTest;
    let unsupported = EvaluationError::UnsupportedAction(kind);
    let bound = int_value(registers, bound.index)?;
    let Some(test) = SelectionSetTest::from_code(int_value(registers, code.index)?) else {
        return Err(unsupported);
    };
    if (test == SelectionSetTest::OneForEach) == groups.is_empty() {
        return Err(unsupported);
    }
    Ok(match test {
        SelectionSetTest::DifferentNames => SelectionTest::DifferentNames,
        SelectionSetTest::DifferentControllers => SelectionTest::DifferentControllers,
        SelectionSetTest::DifferentOwners => SelectionTest::DifferentOwners,
        SelectionSetTest::AtLeast => SelectionTest::AtLeast(bound),
        SelectionSetTest::DifferentNumber(number) => SelectionTest::DifferentNumber(number),
        SelectionSetTest::TotalAtMost(number) => SelectionTest::TotalAtMost { number, bound },
        SelectionSetTest::EmptyOrTotalAtLeast(number) => {
            SelectionTest::EmptyOrTotalAtLeast { number, bound }
        }
        SelectionSetTest::OneForEach => SelectionTest::OneForEach(
            groups
                .iter()
                .map(|group| {
                    object_set_value(registers, group.index)?
                        .iter()
                        .map(|object| match object {
                            ObjectReference::Live(id) => Ok(*id),
                            ObjectReference::LastKnown(_) => {
                                Err(EvaluationError::UnsupportedAction(kind))
                            }
                        })
                        .collect()
                })
                .collect::<Result<_, _>>()?,
        ),
    })
}
fn evaluate_vote(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player, objects, domain] = inputs else {
        return Err(EvaluationError::UnsupportedAction(ActionKind::ConductVote));
    };
    let Some(RuntimeValue::VoteDomain(domain)) = registers.get(domain.index) else {
        return Err(EvaluationError::UnsupportedAction(ActionKind::ConductVote));
    };
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::ConductVote {
        player: player_value(registers, player.index)?,
        objects: object_set_value(registers, objects.index)?.to_vec(),
        domain: domain.clone(),
    }));
    Ok(())
}
