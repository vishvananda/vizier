//! Plan simultaneous movement and follow-ups for a selected object set.

use std::collections::{BTreeMap, BTreeSet};

use super::{CoreActionSink, CoreActionSource, EngineFault, RulesQuery};
use crate::game::draw::DrawInstruction;
use crate::game::evaluator::ObjectSetZoneChange;
use crate::state::{
    ArrivalControlLoss, ConditionalZoneMovePlan, EvaluatedZoneMove, LibraryEdge,
    LibraryPlacementEvidence, LibraryPlacementOrder, MagicEventKind, ObjectReference, ObjectRole,
    RegionPlacement, RegionRandomSelectionEvent, TargetRef, ZoneChangeRequest, ZoneDestination,
    ZoneKind,
};
use vizier_content_magic::AbilityDefId;

pub(super) fn plan(
    query: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    objects: &[ObjectReference],
    procedure: ObjectSetZoneChange,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    match procedure {
        ObjectSetZoneChange::Discard => {
            let mut requests = Vec::new();
            for object in objects {
                if let Some(request) = crate::game::discard_replacement::request(query, object)? {
                    requests.push(request);
                }
            }
            super::push_before(sink, requests)
        }
        // The planner of the whole action handles this one: a sacrifice
        // asks the engine.
        ObjectSetZoneChange::SacrificeAndDiscard => Err(EngineFault::InvalidResolutionEffect),
        ObjectSetZoneChange::ExileAndDraw => {
            exile_and_draw(query, objects, sink);
            Ok(())
        }
        ObjectSetZoneChange::BattlefieldArrivalsWithControlLoss { ability } => {
            move_to_battlefield_and_watch(query, source, objects, ability, sink)
        }
        // This operation needs a committed-arrival receipt and is admitted
        // only by the staged resolution owner, never this proposal-only path.
        ObjectSetZoneChange::ExileAndReturnAtNextEndStep { .. } => {
            Err(EngineFault::InvalidResolutionEffect)
        }
        ObjectSetZoneChange::IntoOwnersGraveyards => {
            let mut requests = Vec::with_capacity(objects.len());
            // Top placement prepends each card, so visit the chosen order
            // backwards. Route the batch through normal replacements.
            for reference in objects.iter().rev() {
                let ObjectReference::Live(object) = reference else {
                    continue;
                };
                if query.object(*object).is_none() {
                    continue;
                }
                let owner = query.owner(*object).ok_or(EngineFault::SpellOwner)?;
                if let Some(request) = crate::game::zone_move::plan(
                    query,
                    &TargetRef::Object(*object),
                    query.location(ZoneKind::Graveyard, Some(owner)),
                    source.controller,
                )? {
                    requests.push(request);
                }
            }
            super::push_before(sink, requests)
        }
        ObjectSetZoneChange::IntoOwnersLibraries { edge } => {
            let evidence = Some(edge);
            super::push_before(
                sink,
                library_requests(query, source, objects, edge, evidence)?,
            )
        }
        ObjectSetZoneChange::BothEndsOfOwnersLibraries { top_count } => {
            let (top, bottom) = objects
                .split_at_checked(top_count)
                .ok_or(EngineFault::InvalidResolutionEffect)?;
            let ordered = |objects: &[ObjectReference], edge| {
                library_requests(query, source, objects, edge, Some(edge))
            };
            let mut requests = ordered(top, LibraryEdge::Top)?;
            requests.extend(ordered(bottom, LibraryEdge::Bottom)?);
            super::push_before(sink, requests)
        }
        ObjectSetZoneChange::RandomBottomOfOwnersLibraries => {
            let order = random_order(query, objects, sink)?;
            let bottom = LibraryEdge::Bottom;
            super::push_before(sink, library_requests(query, source, &order, bottom, None)?)
        }
    }
}

/// A random order of the cards of the set, recorded as one random selection
/// for each region that holds some of them. One pass over the set.
fn random_order(
    query: RulesQuery<'_>,
    objects: &[ObjectReference],
    sink: &mut CoreActionSink<'_>,
) -> Result<Vec<ObjectReference>, EngineFault> {
    let mut regions = BTreeMap::new();
    for reference in objects {
        let ObjectReference::Live(object) = reference else {
            continue;
        };
        if let Some(state) = query.object(*object) {
            regions
                .entry(state.location.region)
                .or_insert_with(Vec::new)
                .push(*object);
        }
    }
    let mut ordered = Vec::with_capacity(objects.len());
    let mut rng_before = query.rng_snapshot();
    for (region, candidates) in regions {
        let (selected, rng_after, draws) =
            crate::game::random_discard::select(candidates.clone(), candidates.len(), rng_before)?;
        ordered.extend(selected.iter().copied().map(ObjectReference::Live));
        sink.mutations
            .push(MagicEventKind::RegionRandomSelection(Box::new(
                RegionRandomSelectionEvent {
                    game: query.address().game,
                    region,
                    candidates,
                    selected,
                    rng_before,
                    rng_after,
                    draws,
                },
            )));
        rng_before = rng_after;
    }
    Ok(ordered)
}

pub(super) struct ConditionalEntry<'a> {
    pub(super) owners_control: bool,
    pub(super) tapped: &'a [ObjectReference],
    pub(super) counted: &'a [(Vec<ObjectReference>, i64, i64)],
}

/// One batch of entries with the tapped status and counters of each card.
/// The work is linear in the cards and the groups.
pub(super) fn plan_conditional(
    query: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    objects: &[ObjectReference],
    entry: &ConditionalEntry<'_>,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let battlefield = query.location(ZoneKind::Battlefield, None);
    let tapped = entry.tapped.iter().collect::<BTreeSet<_>>();
    let counted = entry
        .counted
        .iter()
        .map(|(members, kind, amount)| (members.iter().collect::<BTreeSet<_>>(), *kind, *amount))
        .collect::<Vec<_>>();
    for reference in objects {
        let ObjectReference::Live(object) = reference else {
            continue;
        };
        if query
            .object(*object)
            .is_none_or(|state| state.location == battlefield)
        {
            continue;
        }
        let entering = EvaluatedZoneMove {
            target: TargetRef::Object(*object),
            destination: battlefield,
            controller: if entry.owners_control {
                query.owner(*object).ok_or(EngineFault::SpellOwner)?
            } else {
                source.controller
            },
            enters_tapped: tapped.contains(reference),
        };
        for mut request in crate::game::zone_move::plan_batch(query, vec![entering])? {
            for (members, kind, amount) in &counted {
                if *amount > 0 && members.contains(reference) {
                    crate::game::zone_move_followups::add_entry_counters(
                        &mut request,
                        *kind,
                        *amount,
                    )?;
                }
            }
            sink.requests.push(request);
        }
    }
    Ok(())
}

pub(super) struct AttachedEntry<'a> {
    pub(super) host: Option<&'a ObjectReference>,
    pub(super) owners_control: bool,
    pub(super) among: Option<&'a [ObjectReference]>,
}

/// One batch of entries, each attached to the host where that is legal. A
/// host that is gone or is no permanent is an undefined object (rules 301.5e
/// and 303.4i).
pub(super) fn plan_attached(
    query: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    objects: &[ObjectReference],
    entry: &AttachedEntry<'_>,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let battlefield = query.location(ZoneKind::Battlefield, None);
    let mut requests = Vec::with_capacity(objects.len());
    for reference in objects {
        let ObjectReference::Live(object) = reference else {
            continue;
        };
        if query
            .object(*object)
            .is_none_or(|state| state.location == battlefield)
        {
            continue;
        }
        let controller = if entry.owners_control {
            query.owner(*object).ok_or(EngineFault::SpellOwner)?
        } else {
            source.controller
        };
        requests.extend(crate::game::zone_move::plan(
            query,
            &TargetRef::Object(*object),
            battlefield,
            controller,
        )?);
    }
    if let Some(among) = entry.among {
        // The entry asks for each host before the batch moves.
        let hosts = among
            .iter()
            .filter_map(|host| match host {
                ObjectReference::Live(host) => Some(*host),
                ObjectReference::LastKnown(_) => None,
            })
            .collect::<Vec<_>>();
        sink.requests
            .extend(requests.into_iter().map(|mut request| {
                request.entry_host_among = Some(hosts.clone());
                request
            }));
        return Ok(());
    }
    let host = match entry.host {
        Some(ObjectReference::Live(host)) => query
            .object(*host)
            .is_some_and(|state| state.location == battlefield)
            .then_some(TargetRef::Object(*host)),
        Some(ObjectReference::LastKnown(_)) | None => None,
    };
    sink.requests
        .extend(crate::game::aura_entry::entering_attached(
            query,
            requests,
            host.as_ref(),
        )?);
    Ok(())
}

/// Rule 401.4. The set lists the objects of each owner from the library's end
/// inward, as that owner arranged them. The moves apply in reverse, so the
/// first object ends nearest that end. All moves are one batch. One pass over
/// the set. `arranged` is the end for which each owner chose the order.
fn library_requests(
    query: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    objects: &[ObjectReference],
    edge: LibraryEdge,
    arranged: Option<LibraryEdge>,
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    let mut requests = Vec::with_capacity(objects.len());
    for reference in objects.iter().rev() {
        let ObjectReference::Live(object) = reference else {
            continue;
        };
        let Some(state) = query.object(*object) else {
            continue;
        };
        let owner = query.owner(*object).ok_or(EngineFault::SpellOwner)?;
        // A merged or melded permanent becomes several cards, for which one
        // position is not evidence.
        let single = state
            .representation
            .card_like()
            .is_none_or(|card| card.components().len() <= 1);
        let Some(mut request) = crate::game::zone_move::plan(
            query,
            &TargetRef::Object(*object),
            query.location(ZoneKind::Library, Some(owner)),
            source.controller,
        )?
        else {
            continue;
        };
        let ZoneDestination::Move { placement, .. } = &mut request.destination else {
            return Err(EngineFault::ProgramEvaluation);
        };
        *placement = match edge {
            LibraryEdge::Top => RegionPlacement::Top,
            LibraryEdge::Bottom => RegionPlacement::Bottom,
        };
        requests.push(if let Some(edge) = arranged.filter(|_| single) {
            request.with_library_placement(LibraryPlacementEvidence {
                edge,
                order: LibraryPlacementOrder::ChosenBy(owner),
            })
        } else {
            request
        });
    }
    Ok(requests)
}

fn exile_and_draw(
    query: RulesQuery<'_>,
    objects: &[ObjectReference],
    sink: &mut CoreActionSink<'_>,
) {
    let exile = query.location(ZoneKind::Exile, None);
    let mut requests = Vec::new();
    for reference in objects {
        let ObjectReference::Live(object) = reference else {
            continue;
        };
        let Some(controller) = query.controller(*object) else {
            continue;
        };
        if query.object(*object).is_none() {
            continue;
        }
        requests.push((
            ZoneChangeRequest::move_to(
                *object,
                query.address().game,
                exile,
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            ),
            DrawInstruction {
                player: controller,
                count: 1,
                observation: None,
            },
        ));
    }
    if !requests.is_empty() {
        sink.conditional_zone_moves
            .push(ConditionalZoneMovePlan::BatchWithDraws { requests });
    }
}

fn move_to_battlefield_and_watch(
    query: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    objects: &[ObjectReference],
    ability: AbilityDefId,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let destination = query.location(ZoneKind::Battlefield, None);
    let moves = objects
        .iter()
        .filter_map(|reference| match reference {
            ObjectReference::Live(object) => Some(EvaluatedZoneMove::ordinary(
                TargetRef::Object(*object),
                destination,
                source.controller,
            )),
            ObjectReference::LastKnown(_) => None,
        })
        .collect();
    let requests = crate::game::zone_move::plan_batch(query, moves)?;
    if requests.is_empty() {
        return Ok(());
    }
    let catalog = query.pack.catalog();
    let linked = vizier_content_magic::damage_history_return::linked_sacrifice(catalog, ability)
        .ok_or(EngineFault::AbilityDefinition)?;
    sink.conditional_zone_moves
        .push(ConditionalZoneMovePlan::BatchWithControlLoss {
            requests,
            watcher: ArrivalControlLoss {
                effect: sink.effect_ids.next().ok_or(EngineFault::EffectIdentity)?,
                source: source.source.clone(),
                controller: source.controller,
                program: source.program,
                ability: linked,
            },
        });
    Ok(())
}

/// Every card enters in one batch, and each entry holds its counters
/// (rules 122.6 and 614.12). A token that left the battlefield is skipped
/// by the movement planner (rule 111.8). One pass over the set.
pub(super) fn plan_countered(
    query: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    objects: &[ObjectReference],
    entry: CounteredEntry,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let destination = query.location(ZoneKind::Battlefield, None);
    let moves = objects
        .iter()
        .filter_map(|reference| match reference {
            ObjectReference::Live(object) if query.object(*object).is_some() => Some(*object),
            ObjectReference::Live(_) | ObjectReference::LastKnown(_) => None,
        })
        .map(|object| {
            Ok(EvaluatedZoneMove {
                target: TargetRef::Object(object),
                destination,
                controller: if entry.owners_control {
                    query.owner(object).ok_or(EngineFault::SpellOwner)?
                } else {
                    source.controller
                },
                enters_tapped: entry.tapped,
            })
        })
        .collect::<Result<_, EngineFault>>()?;
    for mut request in crate::game::zone_move::plan_batch(query, moves)? {
        crate::game::zone_move_followups::add_entry_counters(
            &mut request,
            entry.counter,
            entry.amount,
        )?;
        sink.requests.push(request);
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub(super) struct CounteredEntry {
    pub(super) owners_control: bool,
    pub(super) tapped: bool,
    pub(super) counter: i64,
    pub(super) amount: i64,
}
