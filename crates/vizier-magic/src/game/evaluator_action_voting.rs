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
        (
            ActionKind::BindLibrarySelection,
            [player, objects, count, require_count, ordered, owner],
        ) => (
            *player,
            *objects,
            *count,
            bool_value(registers, require_count.index)?,
            bool_value(registers, ordered.index)?,
            *owner,
        ),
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
        },
    ));
    Ok(())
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
