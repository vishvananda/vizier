//! Evaluates typed object-set zone changes and destruction payments.

use vizier_rules::ObjectSetZoneChangeMode;

use crate::ObjectSetZoneChange;

use super::{
    ActionKind, CoreActionEffect, EvaluationError, ProgramEffect, Register, RegisterFile,
    ability_value, bool_value, int_value, object_set_value,
};

pub(super) fn evaluate_object_set_zone_change(
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [objects, mode, operands @ ..] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::ObjectSetZoneChange,
        ));
    };
    let objects = object_set_value(registers, objects.index)?;
    if objects.len() > usize::from(item_bound) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: objects.len(),
            maximum: item_bound,
        });
    }
    let mode = int_value(registers, mode.index)?;
    if let (Some(ObjectSetZoneChangeMode::AtBothEndsOfOwnersLibraries), [bottom]) =
        (ObjectSetZoneChangeMode::from_operand(mode), operands)
    {
        let bottom = object_set_value(registers, bottom.index)?;
        let actual = objects.len() + bottom.len();
        if actual > usize::from(item_bound) {
            return Err(EvaluationError::SelectionBoundExceeded {
                actual,
                maximum: item_bound,
            });
        }
        let both = objects.iter().chain(bottom).cloned().collect::<Vec<_>>();
        if both.iter().collect::<std::collections::BTreeSet<_>>().len() != actual {
            return Err(EvaluationError::UnsupportedAction(
                ActionKind::ObjectSetZoneChange,
            ));
        }
        effects.push(ProgramEffect::CoreAction(
            CoreActionEffect::ObjectSetZoneChange {
                objects: both,
                procedure: ObjectSetZoneChange::BothEndsOfOwnersLibraries {
                    top_count: objects.len(),
                },
            },
        ));
        return Ok(());
    }
    let procedure = match (ObjectSetZoneChangeMode::from_operand(mode), operands) {
        (Some(ObjectSetZoneChangeMode::Discard), []) => ObjectSetZoneChange::Discard,
        (Some(ObjectSetZoneChangeMode::SacrificeAndDiscard), []) => {
            ObjectSetZoneChange::SacrificeAndDiscard
        }
        (Some(ObjectSetZoneChangeMode::ExileAndDraw), []) => ObjectSetZoneChange::ExileAndDraw,
        (Some(ObjectSetZoneChangeMode::OnTopOfOwnersLibraries), []) => {
            ObjectSetZoneChange::IntoOwnersLibraries {
                edge: crate::state::LibraryEdge::Top,
            }
        }
        (Some(ObjectSetZoneChangeMode::AtBottomOfOwnersLibraries), []) => {
            ObjectSetZoneChange::IntoOwnersLibraries {
                edge: crate::state::LibraryEdge::Bottom,
            }
        }
        (Some(ObjectSetZoneChangeMode::IntoOwnersGraveyards), []) => {
            ObjectSetZoneChange::IntoOwnersGraveyards
        }
        (Some(ObjectSetZoneChangeMode::AtRandomBottomOfOwnersLibraries), []) => {
            ObjectSetZoneChange::RandomBottomOfOwnersLibraries
        }
        (Some(ObjectSetZoneChangeMode::BattlefieldArrivalsWithControlLoss), [ability]) => {
            ObjectSetZoneChange::BattlefieldArrivalsWithControlLoss {
                ability: ability_value(registers, ability.index)?,
            }
        }
        (Some(ObjectSetZoneChangeMode::ExileAndReturnAtNextEndStep), [ability]) => {
            ObjectSetZoneChange::ExileAndReturnAtNextEndStep {
                ability: ability_value(registers, ability.index)?,
            }
        }
        (
            Some(
                ObjectSetZoneChangeMode::Discard
                | ObjectSetZoneChangeMode::ExileAndDraw
                | ObjectSetZoneChangeMode::BattlefieldArrivalsWithControlLoss
                | ObjectSetZoneChangeMode::ExileAndReturnAtNextEndStep
                | ObjectSetZoneChangeMode::OnTopOfOwnersLibraries
                | ObjectSetZoneChangeMode::AtBottomOfOwnersLibraries
                | ObjectSetZoneChangeMode::AtRandomBottomOfOwnersLibraries
                | ObjectSetZoneChangeMode::AtBothEndsOfOwnersLibraries
                | ObjectSetZoneChangeMode::IntoOwnersGraveyards
                | ObjectSetZoneChangeMode::SacrificeAndDiscard,
            ),
            _,
        ) => {
            return Err(EvaluationError::UnsupportedAction(
                ActionKind::ObjectSetZoneChange,
            ));
        }
        (None, _) => return Err(EvaluationError::InvalidActionCount(mode)),
    };
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::ObjectSetZoneChange {
            objects: objects.to_vec(),
            procedure,
        },
    ));
    Ok(())
}

pub(super) fn evaluate_destruction_payment(
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let kind = ActionKind::PayOrTakeDamageForDestroyedObjects;
    let [objects, regeneration_allowed, damage, payment] = inputs else {
        return Err(EvaluationError::UnsupportedAction(kind));
    };
    let objects = object_set_value(registers, objects.index)?;
    if objects.len() > usize::from(item_bound) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: objects.len(),
            maximum: item_bound,
        });
    }
    let damage = int_value(registers, damage.index)?;
    let payment = int_value(registers, payment.index)?;
    for amount in [damage, payment] {
        if amount <= 0 {
            return Err(EvaluationError::InvalidActionCount(amount));
        }
    }
    effects.push(
        ProgramEffect::DestroyObjectsThenDamageControllersUnlessPaid {
            objects: objects.to_vec(),
            regeneration_allowed: bool_value(registers, regeneration_allowed.index)?,
            damage,
            payment,
        },
    );
    Ok(())
}

pub(super) fn evaluate_payment_protected_destruction(
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let kind = ActionKind::DestructionPayment;
    let [objects, regeneration_allowed, payer, mana, life] = inputs else {
        return Err(EvaluationError::UnsupportedAction(kind));
    };
    let objects = object_set_value(registers, objects.index)?;
    if objects.len() > usize::from(item_bound) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: objects.len(),
            maximum: item_bound,
        });
    }
    let payer = int_value(registers, payer.index)?;
    let mana = int_value(registers, mana.index)?;
    let life = int_value(registers, life.index)?;
    if mana < 0 || life < 0 || mana == 0 && life == 0 {
        return Err(EvaluationError::InvalidActionCount(mana.min(life)));
    }
    match payer {
        1 if objects.len() == 1 => {
            effects.push(ProgramEffect::AttachedObjectDestructionPayment {
                target: objects[0].clone(),
                mana_amount: mana,
                life_amount: life,
            });
        }
        2 if mana == 0 => effects.push(ProgramEffect::LifePaymentProtectedObjectSet {
            objects: objects.to_vec(),
            regeneration_allowed: bool_value(registers, regeneration_allowed.index)?,
            life,
        }),
        _ => return Err(EvaluationError::InvalidActionCount(payer)),
    }
    Ok(())
}
