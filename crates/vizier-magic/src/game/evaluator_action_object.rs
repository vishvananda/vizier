//! Dispatch typed actions that modify an object.
#[path = "evaluator_action_attached_zone.rs"]
mod attached_zone;
#[path = "evaluator_action_token_copy.rs"]
mod token_copy_exceptions;

use super::{
    ActionKind, CoreActionEffect, EvaluationError, ProgramEffect, Register, RegisterFile, amass,
    class, evaluate_object_owner, evaluate_turn_source_face_up, monstrosity, object_set_value,
    player_value, renown, target_value,
};

pub(super) fn evaluate_object_action(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Option<Result<(), EvaluationError>> {
    if let Some(result) = super::token_creation::evaluate(kind, inputs, registers, effects) {
        return Some(result);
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
        ActionKind::SolveCase => Some(match inputs {
            [target] => target_value(registers, target.index).map(|target| {
                effects.push(ProgramEffect::CoreAction(CoreActionEffect::SolveCase {
                    target: target.clone(),
                }));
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
                    followups: crate::game::evaluator::RelocationEffects {
                        attacking: None,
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
                let operand = super::int_value(registers, status.index)?;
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
        ActionKind::MergeMutatingSpell => Some(super::mutate::evaluate(inputs, registers, effects)),
        ActionKind::MeldObjects => Some(crate::game::evaluator::meld::evaluate(
            inputs, registers, effects,
        )),
        ActionKind::Incubate => Some(super::incubate::evaluate(inputs, registers, effects)),
        ActionKind::Bolster => Some(crate::game::bolster::evaluate(inputs, registers, effects)),
        ActionKind::Amass => Some(amass::evaluate(inputs, registers, effects)),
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
