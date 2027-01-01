//! Root construction for retained card and ability occurrences.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};

use super::{
    AnalysisHandle, CardDefId, MagicEngine, MagicEventKind, ObjectId, PlayerId, RegionPlacement,
    RootBinder, Row, SemanticEffectBinder, SemanticIncarnation, SemanticObjectState,
    SemanticReferenceGraph, SemanticRootHypothesis, SemanticSetup, SimulationError,
    ZoneChangeRequest, ZoneKind, announce, announce_trigger, histories, resolving,
    root_designations, setup_error,
};
use crate::{SemanticHiddenCardSlot, SemanticPastIncarnationHandle, SemanticSnapshotIdentity};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum SharedSuccessor {
    Visible(AnalysisHandle),
    Hidden(SemanticHiddenCardSlot),
}

/// A sampled current successor, or an unlinked cost-only historical witness.
/// A visible hand card has identity and definition but no public-zone row.
#[derive(Clone, Copy)]
pub(super) enum Successor<'a> {
    Public(Row<'a>),
    /// A departed opaque occurrence has neither definition nor successor.
    Opaque {
        owner: PlayerId,
    },
    Private {
        handle: AnalysisHandle,
        owner: PlayerId,
        definition: CardDefId,
        zone: ZoneKind,
    },
    Hidden {
        slot: crate::SemanticHiddenCardSlot,
        definition: CardDefId,
        length: usize,
    },
    /// An explicit hypothesis of a removed historical physical card.
    Retired {
        owner: PlayerId,
        definition: CardDefId,
    },
    /// A cost-only historical witness with no granted physical successor.
    Independent {
        object: ObjectId,
        owner: PlayerId,
        definition: CardDefId,
    },
}

impl Successor<'_> {
    pub(super) fn shared(self) -> Option<SharedSuccessor> {
        match self {
            Self::Public(row) => Some(SharedSuccessor::Visible(row.handle)),
            Self::Private { handle, .. } => Some(SharedSuccessor::Visible(handle)),
            Self::Hidden { slot, .. } => Some(SharedSuccessor::Hidden(slot)),
            Self::Independent { .. } | Self::Retired { .. } | Self::Opaque { .. } => None,
        }
    }

    pub(super) fn handle(self) -> Option<AnalysisHandle> {
        match self {
            Self::Public(row) => Some(row.handle),
            Self::Private { handle, .. } => Some(handle),
            Self::Hidden { .. }
            | Self::Independent { .. }
            | Self::Retired { .. }
            | Self::Opaque { .. } => None,
        }
    }

    pub(super) fn owner(self) -> PlayerId {
        match self {
            Self::Public(row) => row.owner,
            Self::Private { owner, .. }
            | Self::Independent { owner, .. }
            | Self::Opaque { owner }
            | Self::Retired { owner, .. } => owner,
            Self::Hidden { slot, .. } => slot.owner,
        }
    }

    pub(super) fn definition(self, hypothesis: &SemanticRootHypothesis) -> Option<CardDefId> {
        match self {
            Self::Opaque { .. } => None,
            Self::Public(row) => row
                .representation
                .card_definition()
                .or_else(|| hypothesis.opaque_cards.get(&row.handle).copied()),
            Self::Private { definition, .. }
            | Self::Hidden { definition, .. }
            | Self::Independent { definition, .. }
            | Self::Retired { definition, .. } => Some(definition),
        }
    }
}

/// Each retained snapshot with its distinct, recipient-bound successor.
pub(super) fn successors<'a>(
    graph: &'a SemanticReferenceGraph,
    rows: &[Row<'a>],
    hypothesis: &SemanticRootHypothesis,
) -> Result<Vec<(&'a super::super::SemanticSnapshotIdentity, Successor<'a>)>, SimulationError> {
    use SimulationError as Error;
    if hypothesis
        .successors
        .keys()
        .chain(hypothesis.hidden_successors.keys())
        .chain(hypothesis.retired_successors.keys())
        .any(|handle| {
            graph.snapshots.iter().all(|row| {
                row.handle != *handle
                    || row.representation.leaves_no_card()
                    || matches!(row.incarnation, SemanticIncarnation::Present(_))
            })
        })
    {
        return Err(Error::InvalidObservation);
    }
    if hypothesis.indirect_successors.iter().any(|handle| {
        !hypothesis.successors.contains_key(handle)
            && !hypothesis.hidden_successors.contains_key(handle)
    }) {
        return Err(Error::InvalidObservation);
    }
    let mut incarnations = std::collections::BTreeSet::new();
    let mut successors = graph
        .snapshots
        .iter()
        .filter(|snapshot| {
            !snapshot.representation.leaves_no_card()
                && match snapshot.incarnation {
                    SemanticIncarnation::Departed(incarnation) => incarnations.insert(incarnation),
                    SemanticIncarnation::Present(_) => false,
                }
        })
        .map(|snapshot| {
            // All captures of an explicit incarnation share one successor
            // hypothesis. A contradictory extra assignment is not a new card.
            if graph
                .snapshots
                .iter()
                .filter(|other| other.incarnation == snapshot.incarnation)
                .any(|other| {
                    hypothesis.indirect_successors.contains(&other.handle)
                        != hypothesis.indirect_successors.contains(&snapshot.handle)
                        || hypothesis
                            .successors
                            .get(&other.handle)
                            .is_some_and(|value| {
                                Some(value) != hypothesis.successors.get(&snapshot.handle)
                            })
                        || hypothesis
                            .retired_successors
                            .get(&other.handle)
                            .is_some_and(|value| {
                                Some(value) != hypothesis.retired_successors.get(&snapshot.handle)
                            })
                        || hypothesis
                            .hidden_successors
                            .get(&other.handle)
                            .is_some_and(|value| {
                                Some(value) != hypothesis.hidden_successors.get(&snapshot.handle)
                            })
                })
            {
                return Err(Error::InvalidObservation);
            }
            if let Some(definition) = hypothesis.retired_successors.get(&snapshot.handle) {
                if hypothesis.successors.contains_key(&snapshot.handle)
                    || hypothesis.hidden_successors.contains_key(&snapshot.handle)
                {
                    return Err(Error::InvalidObservation);
                }
                return Ok((
                    snapshot,
                    Successor::Retired {
                        owner: snapshot.owner,
                        definition: *definition,
                    },
                ));
            }
            if let Some(slot) = hypothesis.hidden_successors.get(&snapshot.handle) {
                if hypothesis.successors.contains_key(&snapshot.handle)
                    || (slot.owner != snapshot.owner && !graph.ante_enabled())
                {
                    return Err(Error::InvalidObservation);
                }
                let cards = match slot.zone {
                    ZoneKind::Hand => hypothesis.hands.get(&slot.owner),
                    ZoneKind::Library => hypothesis.libraries.get(&slot.owner),
                    ZoneKind::Graveyard
                    | ZoneKind::Battlefield
                    | ZoneKind::Stack
                    | ZoneKind::Exile
                    | ZoneKind::Command
                    | ZoneKind::Ante => return Err(Error::InvalidObservation),
                };
                let cards = cards.ok_or(Error::InvalidObservation)?;
                let definition = cards
                    .get(slot.index as usize)
                    .copied()
                    .ok_or(Error::InvalidObservation)?;
                return Ok((
                    snapshot,
                    Successor::Hidden {
                        slot: *slot,
                        definition,
                        length: cards.len(),
                    },
                ));
            }
            let handle = hypothesis
                .successors
                .get(&snapshot.handle)
                .ok_or(Error::IncompleteKnowledge)?;
            let successor = rows
                .iter()
                .find(|row| row.handle == *handle)
                .copied()
                .or_else(|| {
                    graph
                        .stack
                        .iter()
                        .filter_map(|entry| entry.spell.as_ref())
                        .find(|row| row.handle == *handle)
                })
                .map(Successor::Public)
                .or_else(|| {
                    graph
                        .stack
                        .iter()
                        .filter_map(|entry| entry.spell.as_ref())
                        .find(|row| row.handle == *handle)
                        .map(Successor::Public)
                })
                .or_else(|| {
                    graph
                        .recipient_hand
                        .iter()
                        .find(|card| card.handle == *handle)
                        .map(|card| Successor::Private {
                            handle: card.handle,
                            owner: graph.viewer,
                            definition: card.definition,
                            zone: ZoneKind::Hand,
                        })
                })
                .or_else(|| {
                    graph
                        .visible_other_hands
                        .iter()
                        .find(|card| card.handle == *handle)
                        .map(|card| Successor::Private {
                            handle: card.handle,
                            owner: card.owner,
                            definition: card.definition,
                            zone: ZoneKind::Hand,
                        })
                })
                .or_else(|| {
                    graph
                        .prior_revealed_draws
                        .iter()
                        .chain(graph.revealed_draw.iter())
                        .chain(graph.visible_library.iter())
                        .find(|card| card.handle == *handle)
                        .map(|card| Successor::Private {
                            handle: card.handle,
                            owner: card.owner,
                            definition: card.definition,
                            zone: ZoneKind::Library,
                        })
                })
                .ok_or(Error::InvalidObservation)?;
            if successor.owner() != snapshot.owner && !graph.ante_enabled() {
                return Err(Error::InvalidObservation);
            }
            Ok((snapshot, successor))
        })
        .collect::<Result<Vec<_>, _>>()?;
    order_chains(&mut successors, &hypothesis.successor_chains)?;
    Ok(successors)
}

/// A shared successor needs one exact ordered list of its departed
/// incarnations. Distinct captures of the same incarnation are already grouped.
fn order_chains(
    successors: &mut [(&SemanticSnapshotIdentity, Successor<'_>)],
    chains: &[Vec<SemanticPastIncarnationHandle>],
) -> Result<(), SimulationError> {
    use SimulationError::InvalidObservation;
    let mut members = BTreeMap::<_, BTreeSet<_>>::new();
    let mut endpoints = BTreeMap::new();
    for (snapshot, successor) in successors.iter() {
        let (SemanticIncarnation::Departed(incarnation), Some(endpoint)) =
            (snapshot.incarnation, successor.shared())
        else {
            continue;
        };
        members.entry(endpoint).or_default().insert(incarnation);
        endpoints.insert(incarnation, endpoint);
    }
    members.retain(|_, incarnations| incarnations.len() > 1);
    if members.len() != chains.len() {
        return Err(InvalidObservation);
    }
    if chains.is_empty() {
        return Ok(());
    }
    let mut rank = BTreeMap::new();
    for chain in chains {
        let first = chain.first().ok_or(InvalidObservation)?;
        let endpoint = endpoints.get(first).ok_or(InvalidObservation)?;
        let mut expected = members.remove(endpoint).ok_or(InvalidObservation)?;
        if expected.len() != chain.len() {
            return Err(InvalidObservation);
        }
        for (position, incarnation) in chain.iter().enumerate() {
            if !expected.remove(incarnation) {
                return Err(InvalidObservation);
            }
            rank.insert(*incarnation, position);
        }
    }
    successors.sort_by_key(|(snapshot, _)| match snapshot.incarnation {
        SemanticIncarnation::Departed(incarnation) => rank.get(&incarnation).copied(),
        SemanticIncarnation::Present(_) => None,
    });
    Ok(())
}

/// Creates a token as the row describes: its token card, owner and creator,
/// permanent state and counters, at `placement` in its location.
pub(super) fn create_token<H>(
    setup: &mut SemanticSetup,
    row: &SemanticObjectState<H>,
    placement: RegionPlacement,
    locations: &crate::SemanticLocationBindings,
    binder: &mut RootBinder<'_>,
) -> Result<ObjectId, SimulationError> {
    let object = token_object(setup.engine(), row, locations, binder)?;
    let id = object.id;
    setup
        .stage(vec![MagicEventKind::ObjectCreated {
            object: Box::new(object),
            placement,
        }])
        .map_err(setup_error)?;
    Ok(id)
}

/// Prepares a token without staging it, so missing bindings can be deferred.
pub(super) fn token_object<H>(
    engine: &MagicEngine,
    row: &SemanticObjectState<H>,
    locations: &crate::SemanticLocationBindings,
    binder: &mut RootBinder<'_>,
) -> Result<crate::state::ObjectState, SimulationError> {
    use SimulationError as Error;
    let Some(representation) = row.representation.known() else {
        return Err(Error::IncompleteKnowledge);
    };
    let crate::state::CardSubstrate::Token { definition, .. } = representation.substrate else {
        return Err(Error::InvalidObservation);
    };
    if engine.pack.catalog().token(definition).is_none() {
        return Err(Error::InvalidObservation);
    }
    let designations = super::designations::without_unbuilt_defenders(&row.designations, binder);
    let designations = root_designations(engine, &designations, binder, None)?;
    let representation = {
        let binder = std::cell::RefCell::new(&mut *binder);
        representation.try_map_references(
            |reference| binder.borrow_mut().object(reference),
            |_| Err(Error::InvalidObservation),
            |time| SemanticEffectBinder::timestamp(*binder.borrow_mut(), *time),
            |event| SemanticEffectBinder::event(*binder.borrow_mut(), *event),
        )?
    };
    // A token in another zone is not a permanent (rule 704.5d).
    let location = locations.location(&row.location)?;
    let role = super::super::retained_construction::reconstruct_object_role(
        engine, row, None, location, None, binder, None,
    )?;
    let id = engine
        .state
        .objects()
        .next_ids_with_limit(1, crate::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| Error::WorkBudget)?[0];
    // The records of a token can name the token, but no token makes itself.
    if matches!(
        &representation.substrate,
        crate::state::CardSubstrate::Token { created_by, .. } if *created_by == crate::state::ObjectReference::Live(id)
    ) {
        return Err(Error::IncompleteKnowledge);
    }
    let timestamp = engine.state.next_timestamp;
    Ok(crate::state::ObjectState {
        id,
        game: engine.state.active_game_id(),
        location,
        representation: crate::state::Representation::CardLike(representation),
        role,
        counters: row.counters.clone(),
        keyword_counter_stamps:
            super::super::retained_construction::restore_keyword_counter_stamps(row, binder)?,
        designations: designations.into(),
        provenance: crate::state::ObjectProvenance::created(id, engine.state.next_event),
        created_at: timestamp,
        entered_location_at: timestamp,
    })
}

/// The information a snapshot retained is what the graph recorded, not what
/// a replay reproduces: the replay supplies the incarnation and its place,
/// and cannot supply the effects and relations it left under -- a creature
/// that died enchanted by Weakness, or blocking.
pub(super) fn retain_as_recorded(
    engine: &MagicEngine,
    retained: &mut crate::state::LastKnownState,
    snapshot: &super::super::SemanticSnapshotIdentity,
    standing: &histories::Standing<'_>,
    binder: &mut RootBinder<'_>,
) -> Result<(), SimulationError> {
    snapshot.validate_entry_colors(&engine.pack)?;
    super::designations::restore_attacked_permanent(
        engine,
        &snapshot.designations,
        &mut retained.object,
        binder,
    )?;
    retained.relations =
        histories::relations(engine, snapshot, retained.object.id, standing, binder)?;
    retained.characteristics = vizier_core::Shared::new(snapshot.characteristics.clone());
    super::foretell::restore(engine, snapshot, &mut retained.object, binder)?;
    Ok(())
}

/// Announces a retained activated or triggered occurrence and retires it, so
/// the production transition captures its retained information.
pub(super) fn retain_ability(
    setup: &mut SemanticSetup,
    row: &super::super::SemanticAbilitySnapshot,
    binder: &mut RootBinder<'_>,
) -> Result<(), SimulationError> {
    let object = match (
        row.references.activated.as_ref(),
        row.references.triggered.as_ref(),
    ) {
        (Some(_), None) => announce(setup, &row.references, binder)?,
        (None, Some(_)) => announce_trigger(setup, &row.references, binder)?,
        _ => return Err(SimulationError::InvalidObservation),
    };
    if binder.graph.resolving == Some(crate::SemanticResolvingReference::Ability(row.handle)) {
        resolving::start_departing(setup, object, binder)?;
    }
    let batch = setup
        .engine()
        .construction_batch(&[ZoneChangeRequest::retire(object)])
        .map_err(|_| SimulationError::Construction)?;
    binder
        .abilities
        .insert(row.handle, batch.transitions[0].last_known.id);
    setup
        .stage(vec![MagicEventKind::ZoneChanged(batch)])
        .map_err(setup_error)
}
