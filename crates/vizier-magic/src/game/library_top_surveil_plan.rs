//! One planner for standalone and instruction-staged surveil subsets.

use vizier_core::{ObjectId, PlayerId};

use crate::game::EngineFault;
use crate::game::command::BoundaryPlan;
use crate::game::query::RulesQuery;
use crate::state::{
    MagicEventKind, ObjectLocation, ObjectReference, RegionReorderEvent, RulesSource, TargetRef,
    ZoneKind,
};

#[derive(Clone, Copy)]
pub(in crate::game) struct SurveilSelection<'a> {
    pub requested: u64,
    pub top: &'a [ObjectId],
    pub moved: &'a [ObjectId],
    pub ordered: &'a [ObjectId],
}

pub(in crate::game) fn receipt(
    query: RulesQuery<'_>,
    player: PlayerId,
    requested: u64,
    looked: usize,
) -> MagicEventKind {
    MagicEventKind::Surveilled {
        game: query.address().game,
        player,
        requested,
        looked: looked as u64,
    }
}

pub(in crate::game) fn plan(
    query: RulesQuery<'_>,
    source: ObjectId,
    player: PlayerId,
    destination: ObjectLocation,
    selection: SurveilSelection<'_>,
) -> Result<BoundaryPlan, EngineFault> {
    let SurveilSelection {
        requested,
        top,
        moved,
        ordered,
    } = selection;
    let library = query.location(ZoneKind::Library, Some(player)).region;
    let region = query
        .active_game()
        .regions
        .get(library)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let before = region.loose_objects.clone();
    if before
        .iter()
        .rev()
        .take(top.len())
        .copied()
        .collect::<Vec<_>>()
        != top
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let mut order = ordered.to_vec();
    order.extend(
        top.iter()
            .copied()
            .filter(|object| !moved.contains(object) && !ordered.contains(object)),
    );
    let mut requests = Vec::new();
    for object in moved {
        let request =
            crate::game::zone_move::plan(query, &TargetRef::Object(*object), destination, player)?
                .ok_or(EngineFault::ProgramEvaluation)?;
        requests.push(request);
    }
    let mut mutations = Vec::new();
    if !top.is_empty() {
        let after_identity_epoch = region
            .identity_epoch
            .checked_add(1)
            .ok_or(EngineFault::ProgramEvaluation)?;
        let mut after = before[..before.len() - top.len()].to_vec();
        after.extend(moved.iter().rev().copied());
        after.extend(order.iter().rev().copied());
        mutations.push(MagicEventKind::RegionReordered(RegionReorderEvent {
            game: query.address().game,
            region: library,
            before: before.to_vec(),
            after,
            affected: top.to_vec(),
            before_identity_epoch: region.identity_epoch,
            after_identity_epoch,
        }));
        if let Some(knowledge) = crate::game::knowledge::objects_mutation(
            query,
            &RulesSource::Object(ObjectReference::Live(source)),
            player,
            top,
        )? {
            mutations.push(knowledge);
        }
    }
    Ok(BoundaryPlan {
        before: mutations,
        zone_change_batches: (!requests.is_empty())
            .then_some(requests)
            .into_iter()
            .collect(),
        after: vec![receipt(query, player, requested, top.len())],
        ..BoundaryPlan::default()
    })
}
