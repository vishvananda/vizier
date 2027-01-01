//! Dispatch typed actions that modify an object.
#[path = "evaluator_action_attached_zone.rs"]
mod attached_zone;
#[path = "evaluator_action_become_copy.rs"]
mod become_copy;
#[path = "evaluator_action_token_copy.rs"]
mod token_copy_exceptions;

use super::{
    ActionKind, CoreActionEffect, EvaluationError, ProgramEffect, Register, RegisterFile, amass,
    class, evaluate_object_owner, evaluate_turn_source_face_up, int_value, monstrosity,
    object_set_value, player_value, renown, target_value,
};

fn turn_face_down(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    use vizier_rules::FaceDownCreature;
    let invalid = EvaluationError::UnsupportedAction(ActionKind::TurnFaceDown);
    let (target, profile) = match inputs {
        [target] => (target, FaceDownCreature::Plain),
        [target, profile] => (
            target,
            FaceDownCreature::from_tag(int_value(registers, profile.index)?).ok_or(invalid)?,
        ),
        _ => return Err(invalid),
    };
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::TurnFaceDown {
        target: target_value(registers, target.index)?.clone(),
        profile,
    }));
    Ok(())
}

pub(super) fn evaluate_object_action(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Option<Result<(), EvaluationError>> {
    if let Some(result) = super::token_creation::evaluate(kind, inputs, registers, effects) {
        return Some(result);
    }
    if kind == ActionKind::CreateCopiesForEachOpponent {
        return Some(super::attacking_tokens::evaluate_copies(
            inputs, registers, effects,
        ));
    }
    if kind == ActionKind::CreationBatchWithDelayedEffect {
        return Some(super::attacking_tokens::evaluate_batch(
            inputs, registers, effects,
        ));
    }
    if kind == ActionKind::AttackingTokenBatchWithDelayedSacrifice {
        return Some(super::attacking_tokens::evaluate(
            inputs, registers, effects,
        ));
    }
    if kind == ActionKind::TokenCopyWithKeywordException {
        return Some(token_copy_exceptions::evaluate(inputs, registers, effects));
    }
    if kind == ActionKind::BecomeCopy {
        return Some(become_copy::evaluate(inputs, registers, effects));
    }
    match kind {
        ActionKind::Haunt => Some(match inputs {
            [card, target] => (|| {
                effects.push(ProgramEffect::Haunt {
                    card: super::object_value(registers, card.index)?.clone(),
                    target: target_value(registers, target.index)?.clone(),
                });
                Ok(())
            })(),
            _ => Err(EvaluationError::UnsupportedAction(kind)),
        }),
        ActionKind::FlipObject => Some(match inputs {
            [target] => target_value(registers, target.index).map(|target| {
                effects.push(ProgramEffect::CoreAction(CoreActionEffect::FlipObject {
                    target: target.clone(),
                }));
            }),
            _ => Err(EvaluationError::UnsupportedAction(kind)),
        }),
        ActionKind::Champion => Some(match inputs {
            [source, chosen] => (|| {
                effects.push(ProgramEffect::Champion {
                    source: target_value(registers, source.index)?.clone(),
                    chosen: object_set_value(registers, chosen.index)?.to_vec(),
                });
                Ok(())
            })(),
            _ => Err(EvaluationError::UnsupportedAction(kind)),
        }),
        ActionKind::PairObjects => Some(match inputs {
            [source, partner, controller] => (|| {
                effects.push(ProgramEffect::CoreAction(CoreActionEffect::PairObjects {
                    source: target_value(registers, source.index)?.clone(),
                    partner: {
                        let objects = object_set_value(registers, partner.index)?;
                        let [crate::state::ObjectReference::Live(object)] = objects else {
                            return Ok(());
                        };
                        crate::state::TargetRef::Object(*object)
                    },
                    controller: player_value(registers, controller.index)?,
                }));
                Ok(())
            })(),
            _ => Err(EvaluationError::UnsupportedAction(kind)),
        }),
        ActionKind::BecomeSaddled => Some(match inputs {
            [target] => target_value(registers, target.index).map(|target| {
                effects.push(ProgramEffect::CoreAction(CoreActionEffect::BecomeSaddled {
                    target: target.clone(),
                }));
            }),
            _ => Err(EvaluationError::UnsupportedAction(kind)),
        }),
        ActionKind::PerformBlight => Some(super::blight::evaluate(inputs, registers, effects)),
        ActionKind::Awaken => Some(super::awaken::evaluate(inputs, registers, effects)),
        ActionKind::Earthbend => Some(super::earthbend::evaluate(inputs, registers, effects)),
        ActionKind::ZoneMoveWithTapState => {
            Some(super::relocation_tap::evaluate(inputs, registers, effects))
        }
        ActionKind::ExertObject => Some(match inputs {
            [target, player] => {
                match (
                    target_value(registers, target.index),
                    player_value(registers, player.index),
                ) {
                    (Ok(target), Ok(player)) => {
                        effects.push(ProgramEffect::CoreAction(CoreActionEffect::ExertObject {
                            target: target.clone(),
                            player,
                        }));
                        Ok(())
                    }
                    (Err(error), _) | (_, Err(error)) => Err(error),
                }
            }
            _ => Err(EvaluationError::UnsupportedAction(kind)),
        }),
        ActionKind::RoomDoorChange => {
            Some(super::super::room::evaluate(inputs, registers, effects))
        }
        ActionKind::HarnessObject => Some(match inputs {
            [target] => target_value(registers, target.index).map(|target| {
                effects.push(ProgramEffect::CoreAction(CoreActionEffect::HarnessObject {
                    target: target.clone(),
                }));
            }),
            _ => Err(EvaluationError::UnsupportedAction(kind)),
        }),
        ActionKind::SolveCase => Some(match inputs {
            [target] => target_value(registers, target.index).map(|target| {
                effects.push(ProgramEffect::CoreAction(CoreActionEffect::SolveCase {
                    target: target.clone(),
                }));
            }),
            _ => Err(EvaluationError::UnsupportedAction(kind)),
        }),
        ActionKind::Specialize => Some(match inputs {
            [target, color] => target_value(registers, target.index).and_then(|target| {
                let target = target.clone();
                int_value(registers, color.index).map(|color| {
                    effects.push(ProgramEffect::CoreAction(CoreActionEffect::Specialize {
                        target,
                        color,
                    }));
                })
            }),
            _ => Err(EvaluationError::UnsupportedAction(kind)),
        }),
        ActionKind::AdvanceClassLevel => Some(class::evaluate(inputs, registers, effects)),

        ActionKind::Renown => Some(renown::evaluate(inputs, registers, effects)),
        ActionKind::ReanimateSuspectedObject => Some(match inputs {
            [target, destination, controller] => (|| {
                effects.push(ProgramEffect::RelocateObject {
                    target: target_value(registers, target.index)?.clone(),
                    destination: super::region_value(registers, destination.index)?,
                    controller: player_value(registers, controller.index)?,
                    followups: crate::RelocationEffects {
                        tapped: false,
                        attacking: None,
                        chooses_attacked: false,
                        granted: None,
                        exile_on_departure: false,
                        counter_change: None,
                        unearth: None,
                        suspect: true,
                    },
                });
                Ok(())
            })(),
            _ => Err(EvaluationError::UnsupportedAction(kind)),
        }),
        ActionKind::ClearObjectStatus => Some(match inputs {
            [target, status] => (|| {
                let operand = int_value(registers, status.index)?;
                let status = vizier_rules::ObjectStatusRemoval::from_operand(operand)
                    .ok_or(EvaluationError::UnsupportedAction(kind))?;
                effects.push(ProgramEffect::CoreAction(
                    CoreActionEffect::ClearObjectStatus {
                        target: target_value(registers, target.index)?.clone(),
                        status,
                    },
                ));
                Ok(())
            })(),
            _ => Err(EvaluationError::UnsupportedAction(kind)),
        }),
        ActionKind::RemoveSuspectedObject => Some(match inputs {
            [target] => target_value(registers, target.index).map(|target| {
                effects.push(ProgramEffect::CoreAction(
                    CoreActionEffect::RemoveSuspectedObject {
                        target: target.clone(),
                    },
                ));
            }),
            _ => Err(EvaluationError::UnsupportedAction(kind)),
        }),
        ActionKind::SuspectObject => Some(match inputs {
            [target] => target_value(registers, target.index).map(|target| {
                effects.push(ProgramEffect::CoreAction(CoreActionEffect::SuspectObject {
                    target: target.clone(),
                }));
            }),
            _ => Err(EvaluationError::UnsupportedAction(kind)),
        }),
        ActionKind::Monstrosity => Some(monstrosity::evaluate(inputs, registers, effects)),
        ActionKind::PutTappedAttacking => {
            Some(super::ninjutsu::evaluate(inputs, registers, effects))
        }
        ActionKind::PutAttackingWithChoice => Some(put_attacking(inputs, registers, effects)),
        ActionKind::PutAttackingPlayer => Some(put_attacking_player(inputs, registers, effects)),
        ActionKind::MergeMutatingSpell => Some(super::mutate::evaluate(inputs, registers, effects)),
        ActionKind::MeldObjects => Some(crate::meld::evaluate(inputs, registers, effects)),
        ActionKind::Incubate => Some(super::incubate::evaluate(inputs, registers, effects)),
        ActionKind::CreateTokensSeparately => Some(super::incubate::evaluate_separately(
            inputs, registers, effects,
        )),
        ActionKind::Bolster => Some(crate::payloads::evaluate_bolster_action(
            inputs, registers, effects,
        )),
        ActionKind::Amass => Some(amass::evaluate(inputs, registers, effects)),
        ActionKind::TurnFaceDown => Some(turn_face_down(inputs, registers, effects)),
        ActionKind::TransformObject | ActionKind::PrepareObject => Some(match inputs {
            [target] => {
                let target = target_value(registers, target.index);
                target.map(|target| {
                    effects.push(ProgramEffect::CoreAction(
                        if kind == ActionKind::PrepareObject {
                            CoreActionEffect::PrepareObject {
                                target: target.clone(),
                            }
                        } else {
                            CoreActionEffect::TransformObject {
                                target: target.clone(),
                            }
                        },
                    ));
                })
            }
            _ => Err(EvaluationError::UnsupportedAction(kind)),
        }),
        ActionKind::ChangeObjectOwner => Some(evaluate_object_owner(inputs, registers, effects)),
        ActionKind::MoveAttachedObject | ActionKind::RelocateAttachedObjectWithTapState => Some(
            super::super::attached_object_move::evaluate(kind, inputs, registers, effects),
        ),
        ActionKind::PositionAttachedObjectInLibrary => Some(attached_zone::position_in_library(
            inputs, registers, effects,
        )),
        ActionKind::PhaseOutAttachedObjectUntilNextUntap => Some(
            attached_zone::phase_out_until_next_untap(inputs, registers, effects),
        ),
        ActionKind::TurnSourceFaceUp | ActionKind::TurnSourceFaceUpWithPlusOneCounter => Some(
            evaluate_turn_source_face_up(kind, inputs, registers, effects),
        ),
        _ => None,
    }
}

/// One card enters tapped and attacking from whatever zone holds it. Its
/// controller chooses what it attacks as it enters (rule 508.4).
fn put_attacking(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let unsupported = EvaluationError::UnsupportedAction(ActionKind::PutAttackingWithChoice);
    let [source, battlefield, controller, ref counters @ ..] = *inputs else {
        return Err(unsupported);
    };
    // The creature can enter with counters of one kind (rule 122.6).
    let counter_change = match *counters {
        [] => None,
        [counter, amount] => Some((
            int_value(registers, counter.index)?,
            int_value(registers, amount.index)?,
        )),
        _ => return Err(unsupported),
    };
    effects.push(ProgramEffect::RelocateObject {
        target: target_value(registers, source.index)?.clone(),
        destination: super::region_value(registers, battlefield.index)?,
        controller: player_value(registers, controller.index)?,
        followups: crate::RelocationEffects {
            tapped: true,
            attacking: None,
            chooses_attacked: true,
            granted: None,
            exile_on_departure: false,
            counter_change,
            unearth: None,
            suspect: false,
        },
    });
    Ok(())
}

/// One card enters tapped and attacking the player whom the effect names.
fn put_attacking_player(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [source, battlefield, controller, attacked] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::PutAttackingPlayer,
        ));
    };
    let controller = player_value(registers, controller.index)?;
    let attacked = player_value(registers, attacked.index)?;
    effects.push(ProgramEffect::RelocateObject {
        target: target_value(registers, source.index)?.clone(),
        destination: super::region_value(registers, battlefield.index)?,
        controller,
        followups: crate::RelocationEffects {
            tapped: true,
            attacking: Some(crate::state::AttackingEntry {
                controller,
                defender: crate::state::TargetRef::Player(attacked),
                defending_player: attacked,
            }),
            chooses_attacked: false,
            granted: None,
            exile_on_departure: false,
            counter_change: None,
            unearth: None,
            suspect: false,
        },
    });
    Ok(())
}
