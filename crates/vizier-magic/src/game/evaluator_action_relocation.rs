//! Typed zone relocation and its optional entry and departure effects.

use crate::state::EvaluatedProposal;

use super::{
    ActionKind, CoreActionEffect, EvaluationError, ProgramEffect, Register, RegisterFile,
    ability_value, attachment_relocation, bool_value, int_value, object_set_value, object_value,
    player_value, region_value, target_value,
};

/// A set of cards that enters the battlefield together with counters.
fn countered_set(
    inputs: [Register; 5],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [objects, owners_control, tapped, counter, amount] = inputs;
    let objects = object_set_value(registers, objects.index)?;
    if objects.len() > usize::from(item_bound) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: objects.len(),
            maximum: item_bound,
        });
    }
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::ReturnWithCounters {
            objects: objects.to_vec(),
            owners_control: bool_value(registers, owners_control.index)?,
            tapped: bool_value(registers, tapped.index)?,
            counter: int_value(registers, counter.index)?,
            amount: int_value(registers, amount.index)?,
        },
    ));
    Ok(())
}

/// The two attached entries of a set of cards.
pub(super) fn attached(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Option<Result<(), EvaluationError>> {
    if kind == ActionKind::AttachedEntryAmongSet {
        return Some(attached_entry_among(inputs, registers, item_bound, effects));
    }
    (kind == ActionKind::AttachedEntry)
        .then(|| attached_entry(inputs, registers, item_bound, effects, false))
}

/// A set of cards that enters the battlefield together, attached to one
/// permanent.
pub(in crate::game) fn attached_entry(
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
    undefined_host: bool,
) -> Result<(), EvaluationError> {
    let [objects, host, owners_control] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::AttachedEntry,
        ));
    };
    let objects = object_set_value(registers, objects.index)?;
    if objects.len() > usize::from(item_bound) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: objects.len(),
            maximum: item_bound,
        });
    }
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::AttachedEntry {
        objects: objects.to_vec(),
        host: if undefined_host {
            None
        } else {
            Some(object_value(registers, host.index)?.clone())
        },
        owners_control: bool_value(registers, owners_control.index)?,
        among: None,
    }));
    Ok(())
}

/// A set of cards that enters together, each attached to one permanent of a
/// set.
fn attached_entry_among(
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [objects, hosts, owners_control] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::AttachedEntryAmongSet,
        ));
    };
    let objects = object_set_value(registers, objects.index)?;
    if objects.len() > usize::from(item_bound) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: objects.len(),
            maximum: item_bound,
        });
    }
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::AttachedEntry {
        objects: objects.to_vec(),
        host: None,
        owners_control: bool_value(registers, owners_control.index)?,
        among: Some(object_set_value(registers, hosts.index)?.to_vec()),
    }));
    Ok(())
}

/// A set of cards that enters together, some tapped or with counters.
pub(super) fn conditional_entry(
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let bad = EvaluationError::UnsupportedAction(ActionKind::ConditionalEntry);
    let [objects, owners_control, rest @ ..] = inputs else {
        return Err(bad);
    };
    let mut groups = rest;
    let objects = object_set_value(registers, objects.index)?;
    if objects.len() > usize::from(item_bound) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: objects.len(),
            maximum: item_bound,
        });
    }
    let mut tapped = Vec::new();
    let mut counted = Vec::new();
    while let [members, rest @ ..] = groups {
        let members = object_set_value(registers, members.index)?;
        groups = if let [kind, amount, rest @ ..] = rest
            && kind.value_type == vizier_rules::ValueType::Int
        {
            counted.push((
                members.to_vec(),
                int_value(registers, kind.index)?,
                int_value(registers, amount.index)?,
            ));
            rest
        } else {
            tapped.extend_from_slice(members);
            rest
        };
    }
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::ConditionalEntry {
            objects: objects.to_vec(),
            owners_control: bool_value(registers, owners_control.index)?,
            tapped,
            counted,
        },
    ));
    Ok(())
}

/// The resolving spell's own move (rule 608.2n).
pub(super) fn move_resolving_spell(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let bad = EvaluationError::UnsupportedAction(ActionKind::MoveResolvingSpell);
    let [destination] = inputs else {
        return Err(bad);
    };
    let destination =
        vizier_rules::SpellExitZone::from_tag(int_value(registers, destination.index)?)
            .ok_or(bad)?;
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::MoveResolvingSpell { destination },
    ));
    Ok(())
}

/// A graveyard card that returns with its back face up.
pub(super) fn transformed(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [target, controller, tapped, host @ ..] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::ReturnCardTransformed,
        ));
    };
    let host = host
        .first()
        .map(|host| target_value(registers, host.index).cloned())
        .transpose()?;
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::ReturnCardTransformed {
            target: target_value(registers, target.index)?.clone(),
            controller: player_value(registers, controller.index)?,
            tapped: bool_value(registers, tapped.index)?,
            host,
        },
    ));
    Ok(())
}

pub(super) fn evaluate(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    if kind == ActionKind::CounteredObjectRelocation
        && let &[objects, owners, tapped, counter, amount] = inputs
    {
        let inputs = [objects, owners, tapped, counter, amount];
        return countered_set(inputs, registers, item_bound, effects);
    }
    if kind == ActionKind::PlaceTargetAtLibraryBottom {
        let [target, destination, controller] = inputs else {
            return Err(EvaluationError::UnsupportedAction(kind));
        };
        effects.push(ProgramEffect::CoreAction(
            CoreActionEffect::PlaceTargetInLibrary {
                target: target_value(registers, target.index)?.clone(),
                destination: region_value(registers, destination.index)?,
                controller: player_value(registers, controller.index)?,
                edge: crate::state::LibraryEdge::Bottom,
            },
        ));
        return Ok(());
    }
    if kind == ActionKind::PlaceTargetInLibraryFromTop {
        let [target, destination, controller, depth] = inputs else {
            return Err(EvaluationError::UnsupportedAction(kind));
        };
        let from_top = u32::try_from(int_value(registers, depth.index)?)
            .ok()
            .filter(|depth| *depth > 0)
            .ok_or(EvaluationError::UnsupportedAction(kind))?;
        effects.push(ProgramEffect::CoreAction(
            CoreActionEffect::PlaceTargetFromLibraryTop {
                target: target_value(registers, target.index)?.clone(),
                destination: region_value(registers, destination.index)?,
                controller: player_value(registers, controller.index)?,
                from_top,
            },
        ));
        return Ok(());
    }
    if kind == ActionKind::RelocateObject && inputs.len() == 10 {
        return attachment_relocation::evaluate(inputs, registers, effects);
    }
    let [
        target,
        destination,
        controller,
        ability,
        ordinal,
        grant,
        exile,
        remainder @ ..,
    ] = inputs
    else {
        return Err(EvaluationError::UnsupportedAction(kind));
    };
    let target = target_value(registers, target.index)?.clone();
    let destination = region_value(registers, destination.index)?;
    let controller = player_value(registers, controller.index)?;
    let granted = bool_value(registers, grant.index)?
        .then(|| {
            Ok((
                ability_value(registers, ability.index)?,
                u32::try_from(int_value(registers, ordinal.index)?)
                    .map_err(|_| EvaluationError::UnsupportedAction(kind))?,
            ))
        })
        .transpose()?;
    let exile_on_departure = bool_value(registers, exile.index)?;
    let (counter_change, tapped) = match (kind, remainder) {
        (ActionKind::RelocateObject, []) => (None, false),
        (ActionKind::CounteredObjectRelocation, [counter_kind, amount, enabled, tail @ ..]) => {
            let counter_change = bool_value(registers, enabled.index)?
                .then(|| {
                    Ok((
                        int_value(registers, counter_kind.index)?,
                        int_value(registers, amount.index)?,
                    ))
                })
                .transpose()?;
            let tapped = match tail {
                [] => false,
                [tapped] => bool_value(registers, tapped.index)?,
                _ => return Err(EvaluationError::UnsupportedAction(kind)),
            };
            (counter_change, tapped)
        }
        _ => return Err(EvaluationError::UnsupportedAction(kind)),
    };
    if kind == ActionKind::RelocateObject && granted.is_none() && !exile_on_departure {
        effects.push(ProgramEffect::Proposal(EvaluatedProposal::ZoneMove(
            crate::state::EvaluatedZoneMove::ordinary(target, destination, controller),
        )));
    } else {
        effects.push(ProgramEffect::RelocateObject {
            target,
            destination,
            controller,
            followups: super::super::RelocationEffects {
                tapped,
                attacking: None,
                chooses_attacked: false,
                granted,
                exile_on_departure,
                counter_change,
                unearth: None,
                suspect: false,
            },
        });
    }
    Ok(())
}
