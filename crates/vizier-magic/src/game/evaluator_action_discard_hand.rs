fn evaluate_discard_hand(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let (players, restock_bonus) = match (kind, inputs) {
        (ActionKind::DiscardHand, [player]) => (vec![player_value(registers, player.index)?], None),
        (ActionKind::DiscardHand, [player, bonus]) => {
            let bonus = u16::try_from(int_value(registers, bonus.index)?)
                .map_err(|_| EvaluationError::UnsupportedAction(kind))?;
            if bonus > vizier_rules::MAXIMUM_BOUNDED_ITEMS {
                return Err(EvaluationError::UnsupportedAction(kind));
            }
            (vec![player_value(registers, player.index)?], Some(bonus))
        }
        (ActionKind::DiscardHands, [players]) => {
            (player_set_value(registers, players.index)?.to_vec(), None)
        }
        _ => return Err(EvaluationError::UnsupportedAction(kind)),
    };
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::DiscardHands {
        players,
        restock_bonus,
    }));
    Ok(())
}
