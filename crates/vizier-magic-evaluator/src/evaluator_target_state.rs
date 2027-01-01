use vizier_rules::{ActionKind, LinkedExileProcedureKind, Register, ValueType};

use super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, bool_value, int_value,
    object_set_value, target_value,
};

pub(super) const fn is_action(kind: ActionKind) -> bool {
    matches!(
        kind,
        ActionKind::Phasing
            | ActionKind::SetObjectTapped
            | ActionKind::PhaseOutUntilSourceLeaves
            | ActionKind::ExileTargetAndAttachedAurasUntilSourceLeavesOrUntaps
            | ActionKind::ManageLinkedExile
            | ActionKind::ManageLinkedExileSet
            | ActionKind::ManageMonarchExile
            | ActionKind::TapLandsControlledByTargetPlayer
            | ActionKind::EmptyTargetPlayerManaPool
    )
}

pub(super) fn evaluate(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
    item_bound: u16,
) -> Result<(), EvaluationError> {
    match (kind, inputs) {
        (ActionKind::Phasing, [target]) => {
            effects.push(ProgramEffect::CoreAction(CoreActionEffect::Phasing {
                target: target_value(registers, target.index)?.clone(),
            }));
        }
        (ActionKind::SetObjectTapped, [objects, tapped])
            if objects.value_type == ValueType::ObjectSet =>
        {
            let objects = object_set_value(registers, objects.index)?;
            if objects.len() > usize::from(item_bound) {
                return Err(EvaluationError::SelectionBoundExceeded {
                    actual: objects.len(),
                    maximum: item_bound,
                });
            }
            effects.push(ProgramEffect::CoreAction(
                CoreActionEffect::SetObjectsTapped {
                    objects: objects.to_vec(),
                    tapped: bool_value(registers, tapped.index)?,
                },
            ));
        }
        (ActionKind::SetObjectTapped, [target, tapped]) => {
            effects.push(ProgramEffect::CoreAction(
                CoreActionEffect::SetObjectTapped {
                    target: target_value(registers, target.index)?.clone(),
                    tapped: bool_value(registers, tapped.index)?,
                },
            ));
        }
        (ActionKind::PhaseOutUntilSourceLeaves, [target, phase_in_tapped]) => {
            effects.push(ProgramEffect::PhaseOutUntilSourceLeaves {
                target: target_value(registers, target.index)?.clone(),
                phase_in_tapped: bool_value(registers, phase_in_tapped.index)?,
            });
        }
        (
            ActionKind::ExileTargetAndAttachedAurasUntilSourceLeavesOrUntaps,
            [target, include_attached_auras_and_untap_release],
        ) => {
            effects.push(
                ProgramEffect::ExileTargetAndAttachedAurasUntilSourceLeavesOrUntaps {
                    target: target_value(registers, target.index)?.clone(),
                    require_live_source: false,
                    include_attached_auras_and_untap_release: bool_value(
                        registers,
                        include_attached_auras_and_untap_release.index,
                    )?,
                },
            );
        }
        (ActionKind::ManageLinkedExileSet, [objects] | [objects, _]) => {
            let followup = if let [_, mode] = inputs {
                Some(
                    vizier_rules::LinkedExileSetFollowup::from_operand(int_value(
                        registers, mode.index,
                    )?)
                    .ok_or(EvaluationError::UnsupportedAction(kind))?,
                )
            } else {
                None
            };
            let objects = object_set_value(registers, objects.index)?;
            if objects.len() > usize::from(item_bound) {
                return Err(EvaluationError::SelectionBoundExceeded {
                    actual: objects.len(),
                    maximum: item_bound,
                });
            }
            effects.push(ProgramEffect::ExileSetUntilSourceLeaves {
                objects: objects.to_vec(),
                until_monarch: false,
                followup,
            });
        }
        (ActionKind::ManageMonarchExile, [objects]) => {
            effects.push(ProgramEffect::ExileSetUntilSourceLeaves {
                objects: object_set_value(registers, objects.index)?.to_vec(),
                until_monarch: true,
                followup: None,
            });
        }
        (ActionKind::ManageLinkedExile, [target, mode]) => {
            let target = target_value(registers, target.index)?.clone();
            let procedure =
                LinkedExileProcedureKind::from_operand(int_value(registers, mode.index)?)
                    .ok_or(EvaluationError::UnsupportedAction(kind))?;
            match procedure {
                LinkedExileProcedureKind::ExileLinkedTarget => {
                    let crate::state::TargetRef::Object(object) = target else {
                        return Err(EvaluationError::InvalidObjectReference);
                    };
                    effects.push(ProgramEffect::Champion {
                        source: crate::state::TargetRef::Object(object),
                        chosen: vec![crate::state::ObjectReference::Live(object)],
                    });
                }
                LinkedExileProcedureKind::ReturnChampion => {
                    effects.push(ProgramEffect::ReturnChampion { target });
                }
                LinkedExileProcedureKind::ImprintTarget => {
                    effects.push(ProgramEffect::ImprintExiledTarget { target });
                }
                LinkedExileProcedureKind::RetainTarget => {
                    effects.push(ProgramEffect::RetainExiledTargetForSource { target });
                }
                LinkedExileProcedureKind::RetainTargetAndAurasUntilSourceLeavesOrUntaps => {
                    effects.push(
                        ProgramEffect::ExileTargetAndAttachedAurasUntilSourceLeavesOrUntaps {
                            target,
                            include_attached_auras_and_untap_release: true,
                            require_live_source: false,
                        },
                    );
                }
                LinkedExileProcedureKind::UntilSourceLeaves => {
                    effects.push(
                        ProgramEffect::ExileTargetAndAttachedAurasUntilSourceLeavesOrUntaps {
                            target,
                            include_attached_auras_and_untap_release: false,
                            require_live_source: false,
                        },
                    );
                }
                LinkedExileProcedureKind::WhileSourceRemains => {
                    effects.push(
                        ProgramEffect::ExileTargetAndAttachedAurasUntilSourceLeavesOrUntaps {
                            target,
                            include_attached_auras_and_untap_release: false,
                            require_live_source: true,
                        },
                    );
                }
                LinkedExileProcedureKind::ExileAndReturnTransformed => {
                    effects.push(ProgramEffect::CoreAction(
                        CoreActionEffect::TransformThroughExile {
                            target,
                            under_owner: false,
                        },
                    ));
                }
                LinkedExileProcedureKind::ExileAndReturnTransformedUnderOwner => {
                    effects.push(ProgramEffect::CoreAction(
                        CoreActionEffect::TransformThroughExile {
                            target,
                            under_owner: true,
                        },
                    ));
                }
                LinkedExileProcedureKind::SacrificeSourceAndReturn => {
                    effects.push(ProgramEffect::SacrificeSourceAndReturnLinkedExiles { target });
                }
                LinkedExileProcedureKind::ReturnAtNextEndStep => {
                    effects.push(ProgramEffect::ExileGroupUntilNextEndStep { target });
                }
                LinkedExileProcedureKind::ReturnDelayedGroup => {
                    effects.push(ProgramEffect::ReturnDelayedExileGroup { target });
                }
            }
        }
        (ActionKind::TapLandsControlledByTargetPlayer, [target, mana_ability_only]) => {
            effects.push(ProgramEffect::TapLandsControlledByTargetPlayer {
                target: target_value(registers, target.index)?.clone(),
                mana_ability_only: bool_value(registers, mana_ability_only.index)?,
            });
        }
        (ActionKind::EmptyTargetPlayerManaPool, [target]) => {
            effects.push(ProgramEffect::EmptyTargetPlayerManaPool {
                target: target_value(registers, target.index)?.clone(),
            });
        }
        _ => return Err(EvaluationError::UnsupportedAction(kind)),
    }
    Ok(())
}
