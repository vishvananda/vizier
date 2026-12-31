//! Place exact card incarnations against the library's staged order.
use std::collections::BTreeSet;

use super::EngineFault;
use super::command::{BoundaryContext, stage_boundary_events};
use super::knowledge::{self, ObjectKnowledgeSpec};
use super::query::RulesQuery;
use crate::state::{
    CauseRef, CommittedEvent, EventTransaction, KnowledgeMask, LibraryEnd, LibraryReorder,
    MagicEventKind, ObjectLocation, ObjectReference, RegionOrder, RegionRandomSelectionEvent,
    RegionReorderEvent, ReorderedDeck, RulesSource, ZoneKind,
};
use vizier_core::{EventSeq, ObjectId, RngSnapshot};

pub(super) fn stage(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<EventSeq>,
    instruction: &LibraryReorder,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    if instruction.objects.is_empty() {
        return Ok(Vec::new());
    }
    let query = context.queries.query(transaction.state());
    let library = match instruction.deck {
        ReorderedDeck::Library => query.location(ZoneKind::Library, Some(instruction.player)),
        ReorderedDeck::Planar => query.location(ZoneKind::Command, Some(instruction.player)),
    };
    context
        .queries
        .require_complete_region(transaction.state(), library)?;
    let Some((reorder, sample)) = plan(query, library, instruction, transaction.state().rng)?
    else {
        return Ok(Vec::new());
    };
    let viewers = if sample.is_none() {
        position_viewers(query, instruction.player, &reorder.affected)
    } else {
        Vec::new()
    };
    let positioned = (!viewers.is_empty()).then(|| reorder.affected.clone());
    let mutations = sample
        .map(|selection| MagicEventKind::RegionRandomSelection(Box::new(selection)))
        .into_iter()
        .chain([MagicEventKind::RegionReordered(reorder)])
        .collect();
    let mut events = stage_boundary_events(transaction, context, cause, parent, mutations)?;
    if let Some(objects) = positioned {
        let query = context.queries.query(transaction.state());
        let mut source = context.source.clone();
        if let RulesSource::Object(reference) = &mut source {
            // An ability can be retired before its final library edits.
            if query.resume_information_reference(reference).is_none() {
                // One plan can hold several resolutions and commits with the
                // source of the last one, which does not exist yet. The edit
                // is of the object that resolves now.
                *reference = query
                    .active_flow()
                    .stack
                    .live_resolving()
                    .map(ObjectReference::Live)
                    .ok_or(EngineFault::InvalidResolutionEffect)?;
            }
        }
        let grants = knowledge::objects_mutations_with(
            query,
            &source,
            &viewers,
            &objects,
            &ObjectKnowledgeSpec::SELECTED_POSITION,
        )?;
        if let Some(sequence) = events.last().map(|event| event.sequence) {
            events.extend(stage_boundary_events(
                transaction,
                context,
                CauseRef::Event(sequence),
                Some(sequence),
                grants,
            )?);
        }
    }
    Ok(events)
}

fn position_viewers(
    query: RulesQuery<'_>,
    chooser: vizier_core::PlayerId,
    affected: &[ObjectId],
) -> Vec<vizier_core::PlayerId> {
    let needed = KnowledgeMask(KnowledgeMask::DEFINITION.0 | KnowledgeMask::FACE.0);
    let authority = (affected.len() > 1)
        .then(|| {
            query
                .active_flow()
                .stack
                .live_resolving()
                .and_then(|spell| {
                    super::controlled_play::resolving_spell_authority(query, chooser, spell)
                })
                .or_else(|| {
                    if let Some(crate::state::DecisionAuthority::ControlledBy { player, .. }) =
                        query.active_game().decision_authority.get(&chooser)
                    {
                        Some(*player)
                    } else {
                        None
                    }
                })
        })
        .flatten();
    query
        .active_game()
        .player_ring
        .iter()
        .copied()
        .filter(|viewer| affected.len() == 1 || *viewer == chooser || authority == Some(*viewer))
        .filter(|viewer| {
            affected
                .iter()
                .all(|object| query.object_knowledge(*viewer, *object).contains(needed))
        })
        .collect()
}

fn plan(
    query: RulesQuery<'_>,
    library: ObjectLocation,
    instruction: &LibraryReorder,
    rng_before: RngSnapshot,
) -> Result<Option<(RegionReorderEvent, Option<RegionRandomSelectionEvent>)>, EngineFault> {
    let region = query
        .active_game()
        .regions
        .get(library.region)
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    let top_at_end = match region.order {
        RegionOrder::TopAtEnd => true,
        RegionOrder::TopAtStart => false,
        RegionOrder::Unordered | RegionOrder::Cyclic => {
            return Err(EngineFault::InvalidResolutionEffect);
        }
    };
    let mut selected = BTreeSet::new();
    let mut affected = instruction
        .objects
        .iter()
        .copied()
        .filter(|id| {
            query
                .object(*id)
                .is_some_and(|object| object.location == library)
                && selected.insert(*id)
        })
        .collect::<Vec<_>>();
    if affected.is_empty() {
        return Ok(None);
    }
    let sample = if instruction.random && affected.len() > 1 {
        let (permutation, rng_after, draws) =
            super::random_discard::select(affected.clone(), affected.len(), rng_before)?;
        let candidates = std::mem::replace(&mut affected, permutation);
        Some(RegionRandomSelectionEvent {
            game: query.address().game,
            region: library.region,
            candidates,
            selected: affected.clone(),
            rng_before,
            rng_after,
            draws,
        })
    } else {
        None
    };
    if top_at_end {
        affected.reverse();
    }
    let remaining = region
        .loose_objects
        .iter()
        .copied()
        .filter(|id| !selected.contains(id));
    let mut after = Vec::with_capacity(region.loose_objects.len());
    if (instruction.end == LibraryEnd::Top) == top_at_end {
        after.extend(remaining);
        after.extend(affected.iter().copied());
    } else {
        after.extend(affected.iter().copied());
        after.extend(remaining);
    }
    Ok(Some((
        RegionReorderEvent {
            game: query.address().game,
            region: library.region,
            before: region.loose_objects.to_vec(),
            after,
            affected,
            before_identity_epoch: region.identity_epoch,
            after_identity_epoch: region
                .identity_epoch
                .checked_add(1)
                .ok_or(EngineFault::InvalidResolutionEffect)?,
        },
        sample,
    )))
}
