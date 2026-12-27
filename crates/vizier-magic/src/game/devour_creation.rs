//! Reserve a created token after the actual entry sacrifices have allocated.
use super::super::entry_integer::{
    inspect,
    operand::{EntryOperand, EntryOperandRef},
    visit,
};
use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    CardSubstrate, CauseRef, ObjectProvenance, ObjectReference, Representation, ResolutionMutation,
    RulesSource, ZoneChangeRequest,
};
use vizier_core::ObjectId;

pub(super) fn after_sacrifices(
    engine: &MagicEngine,
    resolver: ObjectId,
    cause: CauseRef,
    sacrifices: &[ZoneChangeRequest],
    mutations: &mut [ResolutionMutation],
) -> Result<(), EngineFault> {
    let mut creations = 0;
    inspect(mutations, &mut |operand| {
        creations += usize::from(matches!(operand, EntryOperandRef::Created(_)));
        Ok(())
    })?;
    if creations == 0 || sacrifices.is_empty() {
        return Ok(());
    }
    // Sacrificed cards create successor incarnations before the created token
    // enters. Derive those allocations through the ordinary move planner.
    let (after, _) = engine.preview_initial_mutations(
        &engine.state,
        RulesSource::Object(ObjectReference::Live(resolver)),
        cause,
        vec![ResolutionMutation::ZoneChanges(sacrifices.to_vec())],
    )?;
    let mut ids = after
        .objects()
        .next_ids_with_limit(creations, crate::game::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::Arena)?
        .into_iter();
    let query = engine.query_environment().query(&after);
    visit(mutations, &mut |operand| {
        if let EntryOperand::Created(object) = operand {
            object.id = ids.next().ok_or(EngineFault::InvalidResolutionEffect)?;
            object.provenance = ObjectProvenance::created(object.id, after.next_event);
            if let Representation::CardLike(card) = &mut object.representation {
                // The creature that made the token, or that it copies, can
                // itself pay Devour. Its values stay fixed while the
                // reference to it becomes last known.
                let maker = match &mut card.substrate {
                    CardSubstrate::Token { created_by, .. } => Some(created_by),
                    CardSubstrate::Components { .. }
                    | CardSubstrate::Opaque { .. }
                    | CardSubstrate::Virtual { .. } => None,
                };
                let copied = card.copy.as_mut().map(|copy| &mut copy.copied_from);
                for reference in maker.into_iter().chain(copied) {
                    query
                        .resume_information_reference(reference)
                        .ok_or(EngineFault::InvalidResolutionEffect)?;
                }
            }
        }
        Ok(())
    })
}
