//! Decode the shared counter-move actions without mutating game state.
use super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, RuntimeValue, int_value,
    object_set_value, object_value, player_value, require, target_value,
};
use crate::state::{ObjectReference, TargetRef};
use vizier_rules::{ActionKind, Register, ValueType};

pub(super) fn evaluate(
    action: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    if action == ActionKind::DistributeMovedCounters {
        return divide_move(inputs, registers, effects);
    }
    if matches!(
        action,
        ActionKind::RemoveChosenCounters
            | ActionKind::MoveChosenCounters
            | ActionKind::MoveChosenCountersOfKind
            | ActionKind::RemoveChosenCountersOfKind
    ) {
        return choose(action, inputs, registers, effects);
    }
    let [source, destination, counter, count] = inputs else {
        return Err(EvaluationError::UnsupportedAction(action));
    };
    let (destination, counter) = if action == ActionKind::TransferChosenCounters {
        let TargetRef::Object(object) = target_value(registers, destination.index)? else {
            return Err(EvaluationError::UnsupportedAction(action));
        };
        let RuntimeValue::CounterKind(kind) =
            require(registers, counter.index, ValueType::CounterKind)?
        else {
            return Err(EvaluationError::UnsupportedAction(action));
        };
        (ObjectReference::Live(*object), Some(*kind))
    } else {
        let tag = int_value(registers, counter.index)?;
        let kind = if tag == vizier_rules::EVERY_COUNTER_KIND {
            None
        } else {
            Some(
                crate::payloads::source_counter_kind_id_from_runtime_tag(tag)
                    .ok_or(EvaluationError::UnsupportedAction(action))?,
            )
        };
        (object_value(registers, destination.index)?.clone(), kind)
    };
    let count = int_value(registers, count.index)?;
    if count < 0 {
        return Err(EvaluationError::InvalidActionCount(count));
    }
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::TransferCounters {
            source: target_value(registers, source.index)?.clone(),
            destination,
            counter,
            count,
        },
    ));
    Ok(())
}

pub(super) fn duplicate_departed(
    inputs: &[Register],
    registers: &RegisterFile,
    maximum: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [donor, destination] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::DuplicateDepartedCounters,
        ));
    };
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::DuplicateDepartedCounters {
            donor: object_value(registers, donor.index)?.clone(),
            destination: target_value(registers, destination.index)?.clone(),
            maximum,
        },
    ));
    Ok(())
}

pub(super) fn adjust_existing(
    inputs: &[Register],
    registers: &RegisterFile,
    maximum: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let invalid = EvaluationError::UnsupportedAction(ActionKind::AdjustExistingCounters);
    let [recipient, chooser] = inputs else {
        return Err(invalid);
    };
    let TargetRef::Object(target) = target_value(registers, recipient.index)? else {
        return Err(invalid);
    };
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::AdjustExistingCounters(crate::state::CounterAdjustmentInstruction {
            target: *target,
            player: player_value(registers, chooser.index)?,
            maximum,
            current_kind: None,
            add: Vec::new(),
        }),
    ));
    Ok(())
}

pub(super) fn copied_kinds(
    inputs: &[Register],
    registers: &RegisterFile,
    maximum: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let action = ActionKind::DistributeCopiedCounterKinds;
    let [player, holders, recipients] = inputs else {
        return Err(EvaluationError::UnsupportedAction(action));
    };
    let live = |set: &Register| {
        let objects = object_set_value(registers, set.index)?;
        if objects.len() > usize::from(maximum) {
            return Err(EvaluationError::UnsupportedAction(action));
        }
        Ok(objects
            .iter()
            .filter_map(|reference| match reference {
                ObjectReference::Live(id) => Some(*id),
                ObjectReference::LastKnown(_) => None,
            })
            .collect())
    };
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::DistributeCopiedCounterKinds {
            chooser: player_value(registers, player.index)?,
            holders: live(holders)?,
            recipients: live(recipients)?,
        },
    ));
    Ok(())
}

pub(super) fn distribute(
    inputs: &[Register],
    registers: &RegisterFile,
    maximum: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let action = ActionKind::DistributeCountersAtResolution;
    let [chooser, candidates, counter, total] = inputs else {
        return Err(EvaluationError::UnsupportedAction(action));
    };
    let chooser = player_value(registers, chooser.index)?;
    let total = int_value(registers, total.index)?;
    if total < 0 {
        return Err(EvaluationError::InvalidActionCount(total));
    }
    let counter = crate::payloads::source_counter_kind_id_from_runtime_tag(int_value(
        registers,
        counter.index,
    )?)
    .ok_or(EvaluationError::UnsupportedAction(action))?;
    let candidates = object_set_value(registers, candidates.index)?;
    if candidates.len() > usize::from(maximum) {
        return Err(EvaluationError::UnsupportedAction(action));
    }
    let candidates = candidates
        .iter()
        .map(|reference| match reference {
            ObjectReference::Live(object) => Ok(*object),
            ObjectReference::LastKnown(_) => Err(EvaluationError::UnsupportedAction(action)),
        })
        .collect::<Result<_, _>>()?;
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::CounterDistribution(crate::state::CounterDistributionInstruction {
            chooser,
            counter,
            total,
            candidates,
        }),
    ));
    Ok(())
}

/// A reference to the donor's former incarnation cannot supply counters.
fn divide_move(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let invalid = EvaluationError::UnsupportedAction(ActionKind::DistributeMovedCounters);
    let [player, recipients, source, tag] = inputs else {
        return Err(invalid);
    };
    let player = player_value(registers, player.index)?;
    let kind =
        crate::payloads::source_counter_kind_id_from_runtime_tag(int_value(registers, tag.index)?)
            .ok_or(EvaluationError::UnsupportedAction(
                ActionKind::DistributeMovedCounters,
            ))?;
    let candidates = object_set_value(registers, recipients.index)?;
    if candidates.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        return Err(invalid);
    }
    let ObjectReference::Live(source) = object_value(registers, source.index)? else {
        return Ok(());
    };
    let mut holders = Vec::with_capacity(candidates.len());
    for reference in candidates {
        match reference {
            ObjectReference::Live(object) if object != source => holders.push(*object),
            ObjectReference::Live(_) => {}
            ObjectReference::LastKnown(_) => return Err(invalid),
        }
    }
    let choice = crate::state::CounterChoiceInstruction {
        player,
        holders,
        donor: Some(*source),
        destination: None,
        kind: Some(kind),
        minimum: 0,
        maximum: u32::MAX,
        picks: Vec::new(),
    };
    if !choice.valid_direction() {
        return Err(invalid);
    }
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::CounterChoice(
        choice,
    )));
    Ok(())
}

/// The bounds of a chosen removal or move. The holders are pruned to those
/// with counters as the choice starts.
fn choose(
    action: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let invalid = EvaluationError::UnsupportedAction(action);
    let (player, holders, destination, least, most, kind) = match (action, inputs) {
        (ActionKind::RemoveChosenCounters, [player, holders, least, most]) => {
            (player, holders, None, least, most, None)
        }
        (ActionKind::RemoveChosenCountersOfKind, [player, holders, kind, least, most]) => {
            let kind = crate::payloads::source_counter_kind_id_from_runtime_tag(int_value(
                registers, kind.index,
            )?)
            .ok_or(EvaluationError::UnsupportedAction(action))?;
            (player, holders, None, least, most, Some(kind))
        }
        (ActionKind::MoveChosenCounters, [player, holders, destination, least, most]) => {
            let TargetRef::Object(object) = target_value(registers, destination.index)? else {
                return Err(invalid);
            };
            (player, holders, Some(*object), least, most, None)
        }
        (
            ActionKind::MoveChosenCountersOfKind,
            [player, holders, destination, least, most, kind],
        ) => {
            let TargetRef::Object(object) = target_value(registers, destination.index)? else {
                return Err(invalid);
            };
            let kind = crate::payloads::source_counter_kind_id_from_runtime_tag(int_value(
                registers, kind.index,
            )?)
            .ok_or(EvaluationError::UnsupportedAction(action))?;
            (player, holders, Some(*object), least, most, Some(kind))
        }
        _ => return Err(invalid),
    };
    let holders = object_set_value(registers, holders.index)?;
    if holders.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        return Err(invalid);
    }
    let holders = holders
        .iter()
        .map(|reference| match reference {
            ObjectReference::Live(object) => Ok(*object),
            ObjectReference::LastKnown(_) => Err(EvaluationError::UnsupportedAction(action)),
        })
        .collect::<Result<_, _>>()?;
    // A number above what counters can reach asks for all of them.
    let bounded = |register: &Register| {
        int_value(registers, register.index)
            .map(|number| u32::try_from(number.max(0)).unwrap_or(u32::MAX))
    };
    let most = bounded(most)?;
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::CounterChoice(
        crate::state::CounterChoiceInstruction {
            player: player_value(registers, player.index)?,
            holders,
            destination,
            kind,
            minimum: bounded(least)?.min(most),
            donor: None,
            maximum: most,
            picks: Vec::new(),
        },
    )));
    Ok(())
}

pub(super) fn another_of_each(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [recipient] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::GiveAnotherOfEachCounter,
        ));
    };
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::GiveAnotherOfEachCounter {
            recipient: target_value(registers, recipient.index)?.clone(),
        },
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizier_content_magic::CounterKind;
    use vizier_core::{ObjectId, PlayerId};

    fn fixture() -> (Vec<Register>, RegisterFile, ObjectId, ObjectId) {
        let donor = ObjectId::from_parts(10, 1);
        let destination = ObjectId::from_parts(11, 1);
        let inputs = vec![
            Register::new(0, ValueType::Player),
            Register::new(1, ValueType::ObjectSet),
            Register::new(2, ValueType::Target),
            Register::new(3, ValueType::Int),
            Register::new(4, ValueType::Int),
            Register::new(5, ValueType::Int),
        ];
        let mut registers = RegisterFile::new(6);
        registers.insert(0, RuntimeValue::Player(PlayerId(0)));
        registers.insert(
            1,
            RuntimeValue::ObjectSet(vec![ObjectReference::Live(donor)]),
        );
        registers.insert(2, RuntimeValue::Target(TargetRef::Object(destination)));
        registers.insert(3, RuntimeValue::Int(0));
        registers.insert(4, RuntimeValue::Int(i64::MAX));
        registers.insert(
            5,
            RuntimeValue::Int(CounterKind::PlusOnePlusOne.runtime_tag()),
        );
        (inputs, registers, donor, destination)
    }

    #[test]
    fn divided_move_keeps_the_donor_separate_and_rejects_duplicates() {
        let (inputs, mut registers, recipient, source) = fixture();
        let args = [
            inputs[0],
            inputs[1],
            Register::new(2, ValueType::Object),
            inputs[5],
        ];
        registers.insert(2, RuntimeValue::Object(ObjectReference::Live(source)));
        registers.insert(
            1,
            RuntimeValue::ObjectSet(vec![
                ObjectReference::Live(source),
                ObjectReference::Live(recipient),
            ]),
        );
        let mut effects = Vec::new();
        let action = ActionKind::DistributeMovedCounters;
        evaluate(action, &args, &registers, &mut effects).unwrap();
        let [ProgramEffect::CoreAction(CoreActionEffect::CounterChoice(request))] =
            effects.as_slice()
        else {
            panic!("counter choice")
        };
        assert_eq!(request.donor, Some(source));
        assert_eq!(request.destination, None);
        assert_eq!(request.holders, [recipient]);
        assert_eq!(request.player, PlayerId(0));
        assert_eq!(request.minimum, 0);
        assert_eq!(request.maximum, u32::MAX);
        assert!(request.valid_direction());
        registers.insert(
            1,
            RuntimeValue::ObjectSet(vec![ObjectReference::Live(recipient); 2]),
        );
        effects.clear();
        assert!(evaluate(action, &args, &registers, &mut effects).is_err());
        assert!(effects.is_empty());
    }

    #[test]
    fn named_removal_uses_the_fixed_kind_without_a_destination() {
        let (inputs, mut registers, donor, _) = fixture();
        let action = ActionKind::RemoveChosenCountersOfKind;
        let args = [inputs[0], inputs[1], inputs[5], inputs[3], inputs[4]];
        let mut effects = Vec::new();
        evaluate(action, &args, &registers, &mut effects).unwrap();
        let [ProgramEffect::CoreAction(CoreActionEffect::CounterChoice(choice))] =
            effects.as_slice()
        else {
            panic!("expected a counter choice");
        };
        assert_eq!(choice.player, PlayerId(0));
        assert_eq!(choice.holders, vec![donor]);
        assert_eq!(choice.destination, None);
        assert_eq!(
            choice.kind,
            Some(vizier_magic_state::counter_kind::kind_id(
                CounterKind::PlusOnePlusOne
            ))
        );
        assert_eq!((choice.minimum, choice.maximum), (0, u32::MAX));
        effects.clear();
        assert!(evaluate(action, &args[..4], &registers, &mut effects).is_err());
        registers.insert(5, RuntimeValue::Int(-1));
        assert!(evaluate(action, &args, &registers, &mut effects).is_err());
        assert!(effects.is_empty());
    }

    #[test]
    fn named_kind_and_legacy_choices_keep_their_bounds_and_holders() {
        let (inputs, registers, donor, destination) = fixture();
        for (action, operands, expected_kind) in [
            (
                ActionKind::MoveChosenCountersOfKind,
                &inputs[..],
                Some(CounterKind::PlusOnePlusOne),
            ),
            (ActionKind::MoveChosenCounters, &inputs[..5], None),
        ] {
            let mut effects = Vec::new();
            evaluate(action, operands, &registers, &mut effects).unwrap();
            let [ProgramEffect::CoreAction(CoreActionEffect::CounterChoice(choice))] =
                effects.as_slice()
            else {
                panic!("expected counter choice");
            };
            assert_eq!(choice.player, PlayerId(0));
            assert_eq!(choice.holders, vec![donor]);
            assert_eq!(choice.destination, Some(destination));
            assert_eq!(choice.minimum, 0);
            assert_eq!(choice.maximum, u32::MAX);
            assert!(choice.picks.is_empty());
            assert_eq!(
                choice.kind,
                expected_kind.map(vizier_magic_state::counter_kind::kind_id)
            );
        }
    }

    #[test]
    fn named_kind_accepts_other_known_kinds_but_refuses_a_player_destination() {
        let (inputs, mut registers, _, _) = fixture();
        for &kind in CounterKind::ALL {
            registers.insert(5, RuntimeValue::Int(kind.runtime_tag()));
            let mut effects = Vec::new();
            evaluate(
                ActionKind::MoveChosenCountersOfKind,
                &inputs,
                &registers,
                &mut effects,
            )
            .unwrap();
            let [ProgramEffect::CoreAction(CoreActionEffect::CounterChoice(choice))] =
                effects.as_slice()
            else {
                panic!("expected counter choice");
            };
            assert_eq!(
                choice.kind,
                Some(vizier_magic_state::counter_kind::kind_id(kind))
            );
        }

        registers.insert(2, RuntimeValue::Target(TargetRef::Player(PlayerId(1))));
        let mut effects = Vec::new();
        assert!(
            evaluate(
                ActionKind::MoveChosenCountersOfKind,
                &inputs,
                &registers,
                &mut effects
            )
            .is_err()
        );
        assert!(effects.is_empty());
    }

    #[test]
    fn named_kind_rejects_unknown_and_unrestricted_tags_before_emitting() {
        let (inputs, mut registers, _, _) = fixture();
        for tag in [vizier_rules::EVERY_COUNTER_KIND, 0, 254, 255, 256, i64::MAX] {
            registers.insert(5, RuntimeValue::Int(tag));
            let mut effects = Vec::new();
            assert!(
                evaluate(
                    ActionKind::MoveChosenCountersOfKind,
                    &inputs,
                    &registers,
                    &mut effects
                )
                .is_err()
            );
            assert!(effects.is_empty());
        }
        let mut effects = Vec::new();
        assert!(
            evaluate(
                ActionKind::MoveChosenCountersOfKind,
                &inputs[..5],
                &registers,
                &mut effects
            )
            .is_err()
        );
        assert!(effects.is_empty());
    }
}
