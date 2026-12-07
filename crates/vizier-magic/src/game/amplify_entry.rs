//! Amplify's Magic eligibility hook for the shared entry object-selection path.
use super::Choice;
use crate::game::in_flight::ObjectGroupChoiceSpec;
use crate::game::resolution_evaluation::entry_integer::operand::EntryOperandRef;
use crate::game::{EngineFault, MagicEngine, ObjectGroupChoiceKind};
use crate::state::{CopyState, ZoneDestination, ZoneKind};
use vizier_content_magic::SubtypeId;
use vizier_core::ObjectId;

pub(super) fn subtypes(
    engine: &MagicEngine,
    object: ObjectId,
    copy: Option<&CopyState>,
) -> Vec<SubtypeId> {
    copy.map_or_else(
        || {
            engine
                .rules_query()
                .current_characteristics_shared(object)
                .map(|c| c.type_line.subtypes.to_vec())
                .unwrap_or_default()
        },
        |copy| copy.copiable.type_line.subtypes.to_vec(),
    )
}

pub(super) fn operand_subtypes(
    engine: &MagicEngine,
    operand: &EntryOperandRef<'_>,
) -> Vec<SubtypeId> {
    match operand {
        EntryOperandRef::Move(request) => {
            let copy = match &request.destination {
                ZoneDestination::Move { copy, .. } => copy.as_deref(),
                ZoneDestination::Retire => None,
            };
            subtypes(engine, request.object, copy)
        }
        EntryOperandRef::Created(object) => {
            crate::state::characteristics::copiable_values_for_object(
                object,
                engine.pack.catalog(),
                &engine.characteristic_rules,
            )
            .map(|c| c.type_line.subtypes.into_vec())
            .unwrap_or_default()
        }
        EntryOperandRef::Meld(_) => Vec::new(),
    }
}

pub(super) fn offered(
    engine: &MagicEngine,
    choice: &Choice,
) -> Result<ObjectGroupChoiceSpec, EngineFault> {
    let mut candidates =
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(choice.player)))
            .iter()
            .copied()
            .filter(|object| *object != choice.entrant)
            .filter(|object| {
                engine
                    .rules_query()
                    .current_characteristics_shared(*object)
                    .is_ok_and(|c| {
                        engine.pack.creature_types.iter().any(|ty| {
                            choice.subtypes.contains(ty) && c.type_line.subtypes.contains(ty)
                        })
                    })
            })
            .collect::<Vec<_>>();
    candidates.sort_unstable();
    Ok(ObjectGroupChoiceSpec {
        source: Some(choice.entrant),
        kind: ObjectGroupChoiceKind::RevealHandCards,
        minimum: 0,
        maximum: u32::try_from(candidates.len()).map_err(|_| EngineFault::ProgramEvaluation)?,
        ordered: false,
        candidates,
    })
}
