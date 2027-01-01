//! Construct retained objects only after their referenced objects exist. Spell
//! snapshots can name departed tokens, tokens can name retained creators, and
//! a snapshot's relations can name other snapshots and present objects.
//!
//! A retained card is moved out to the incarnation its snapshot describes,
//! and retired back to its place once every row its relations name is bound.
//! Two creatures that traded in combat name each other, so each stands before
//! either retires, as both were live when production captured them.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::{BTreeMap, VecDeque};

use vizier_core::{ObjectId, PlayerId};

use super::super::retained_construction::reconstruct_placement_with_owner;
use super::retained::{Successor, create_token, retain_as_recorded, token_object};
use super::{
    RootBinder, Row, SemanticSetup, captures, cost_root, opaque, reconstruct_object_placement,
    resolving, root_designations, set_row_face, setup_error,
};
use crate::state::{
    LastKnownId, MagicEventKind, ObjectLocation, ObjectRole, RegionId, RegionPlacement,
    RelationEndpoint, RelationSnapshot, ZoneChangeRequest, ZoneKind,
};
use crate::{
    AnalysisHandle, MagicEngine, SemanticLocationBindings, SemanticObjectReference,
    SemanticReferenceGraph, SemanticSnapshotHandle, SemanticSnapshotIdentity, SimulationError,
};

/// Retained cards moved out of their places and not yet retired.
#[derive(Default)]
pub(super) struct Standing<'a> {
    cards: Vec<StandingCard<'a>>,
    /// Each region's order, by object, before its first card left it. A
    /// retired card's successor takes that card's place in it.
    order: BTreeMap<RegionId, BTreeMap<ObjectId, usize>>,
    indirect: std::collections::BTreeSet<SemanticSnapshotHandle>,
}

struct StandingCard<'a> {
    snapshot: &'a SemanticSnapshotIdentity,
    successor: Successor<'a>,
    object: ObjectId,
    home: Home,
    remaining: VecDeque<&'a SemanticSnapshotIdentity>,
}

struct PendingCard<'a> {
    snapshot: &'a SemanticSnapshotIdentity,
    remaining: VecDeque<&'a SemanticSnapshotIdentity>,
    successor: Successor<'a>,
    object: ObjectId,
    /// The final location and order of a witness already between visits.
    home: Option<Home>,
}

#[derive(Clone, Copy)]
struct Home {
    location: ObjectLocation,
    position: Option<usize>,
}

impl<'a> PendingCard<'a> {
    fn stand(self, object: ObjectId, home: Home) -> StandingCard<'a> {
        StandingCard {
            snapshot: self.snapshot,
            successor: self.successor,
            object,
            home,
            remaining: self.remaining,
        }
    }
}

pub(super) struct CardHistories<'a, 'links> {
    pub visits: Vec<(&'a SemanticSnapshotIdentity, Successor<'a>)>,
    pub indirect: &'links std::collections::BTreeSet<SemanticSnapshotHandle>,
    pub tokens: &'links [(usize, Row<'links>)],
}

impl Standing<'_> {
    pub(super) fn object(&self, handle: SemanticSnapshotHandle) -> Option<ObjectId> {
        self.cards
            .iter()
            .find(|card| card.snapshot.handle == handle)
            .map(|card| card.object)
    }
}

pub(super) fn install(
    setup: &mut SemanticSetup,
    graph: &SemanticReferenceGraph,
    cards: CardHistories<'_, '_>,
    witnesses: &mut BTreeMap<vizier_core::PlayerId, VecDeque<ObjectId>>,
    locations: &SemanticLocationBindings,
    binder: &mut RootBinder<'_>,
    completion: cost_root::RootCompletion<'_>,
) -> Result<std::collections::BTreeSet<AnalysisHandle>, SimulationError> {
    let CardHistories {
        visits,
        indirect,
        tokens,
    } = cards;
    let relocated = visits
        .iter()
        .filter_map(|(_, successor)| successor.handle())
        .collect();
    let mut staged = resolving::StagedSpells::default();
    resolving::bind_ready_spells(
        setup,
        witnesses,
        locations,
        binder,
        completion,
        &relocated,
        &mut staged,
    )?;
    let mut cards =
        bind_card_witnesses(setup, visits, binder, locations, &staged.history_witnesses)?;
    let resolving = match graph.resolving {
        Some(crate::SemanticResolvingReference::Object(SemanticObjectReference::Snapshot(
            handle,
        ))) => Some(handle),
        None
        | Some(
            crate::SemanticResolvingReference::Ability(_)
            | crate::SemanticResolvingReference::Object(SemanticObjectReference::Present(_)),
        ) => None,
    };
    let mut live = tokens.iter().copied().collect::<VecDeque<_>>();
    let mut departed_incarnations = std::collections::BTreeSet::new();
    let mut departed = graph
        .snapshots
        .iter()
        .filter(|row| {
            row.representation.leaves_no_card()
                && match row.incarnation {
                    crate::SemanticIncarnation::Departed(id) => departed_incarnations.insert(id),
                    crate::SemanticIncarnation::Present(_) => false,
                }
        })
        .collect::<Vec<_>>();
    let mut captures = captures::pending(graph);
    let mut opaque_incarnations = std::collections::BTreeSet::new();
    let mut opaque = graph
        .snapshots
        .iter()
        .filter(|row| {
            let crate::SemanticIncarnation::Departed(incarnation) = row.incarnation else {
                return false;
            };
            opaque::cost_row(completion, row) && opaque_incarnations.insert(incarnation)
        })
        .collect::<Vec<_>>();
    let mut standing = Standing {
        indirect: indirect.clone(),
        ..Standing::default()
    };
    loop {
        let bound_snapshots = binder.snapshots.len();
        let before = (
            cards.len(),
            standing.cards.len(),
            live.len(),
            departed.len(),
            captures.len(),
            opaque.len(),
            bound_snapshots,
            staged.placed.len(),
        );
        if cards.is_empty()
            && standing.cards.is_empty()
            && live.is_empty()
            && departed.is_empty()
            && captures.is_empty()
            && opaque.is_empty()
        {
            return Ok(staged.placed);
        }
        stand_cards(
            setup,
            &mut cards,
            &mut standing,
            resolving,
            locations,
            binder,
        )?;
        stand_opaque(
            setup,
            &mut opaque,
            &mut standing,
            resolving,
            locations,
            binder,
        )?;
        captures::ready(setup, &mut captures, &standing, locations, binder)?;
        retire_cards(setup, &mut standing, &mut cards, locations, binder)?;
        // Retiring a cost witness can make its spell ready. A departed copy
        // may in turn need that spell's live stack identity.
        if binder.snapshots.len() != bound_snapshots {
            resolving::bind_ready_spells(
                setup,
                witnesses,
                locations,
                binder,
                completion,
                &relocated,
                &mut staged,
            )?;
        }
        ready_live_tokens(setup, &mut live, locations, binder)?;
        stand_departed_derived_objects(
            setup,
            &mut departed,
            &mut standing,
            resolving,
            locations,
            binder,
        )?;
        // Each pass stands or consumes at least one bounded graph row, or
        // rejects a missing dependency. No unresolved record is staged
        // speculatively.
        if (
            cards.len(),
            standing.cards.len(),
            live.len(),
            departed.len(),
            captures.len(),
            opaque.len(),
            binder.snapshots.len(),
            staged.placed.len(),
        ) == before
            && !resolving::bind_live_copies(setup, locations, binder, completion, &mut staged)?
        {
            return Err(SimulationError::IncompleteKnowledge);
        }
    }
}

fn bind_card_witnesses<'a>(
    setup: &mut SemanticSetup,
    cards: Vec<(&'a SemanticSnapshotIdentity, Successor<'a>)>,
    binder: &mut RootBinder<'_>,
    locations: &SemanticLocationBindings,
    stack_witnesses: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<Vec<PendingCard<'a>>, SimulationError> {
    let mut histories = Vec::<PendingCard<'_>>::new();
    let mut by_object = BTreeMap::<ObjectId, usize>::new();
    for (snapshot, successor) in cards {
        let mut home = None;
        let object = match successor {
            Successor::Independent { object, .. } => object,
            Successor::Retired { owner, definition } => {
                meld_history::create(setup, snapshot, owner, definition)?
            }
            Successor::Hidden { slot, length, .. } => hidden_witness(setup, binder, slot, length)?,
            Successor::Public(row) if stack_witnesses.contains_key(&row.handle) => {
                home = Some(Home {
                    location: locations.location(&row.location)?,
                    position: None,
                });
                stack_witnesses[&row.handle]
            }
            Successor::Public(_) | Successor::Private { .. } | Successor::Opaque { .. } => *binder
                .objects
                .get(&successor.handle().ok_or(SimulationError::Construction)?)
                .ok_or(SimulationError::IncompleteKnowledge)?,
        };
        if let Some(&index) = by_object.get(&object) {
            let history = &mut histories[index];
            if successor.shared().is_none() || history.successor.shared() != successor.shared() {
                return Err(SimulationError::InvalidObservation);
            }
            history.remaining.push_back(snapshot);
        } else {
            by_object.insert(object, histories.len());
            histories.push(PendingCard {
                snapshot,
                remaining: VecDeque::new(),
                successor,
                object,
                home,
            });
        }
    }
    // The initial witness represents the physical card. Its present handle
    // can bind only after its final placement, even for one historical visit.
    // Otherwise a retained spell can target the witness before it moves and
    // the movement reducer will turn that target into a synthetic snapshot.
    for history in &histories {
        if let Some(handle) = history.successor.handle() {
            binder.objects.remove(&handle);
        }
    }
    Ok(histories)
}

fn hidden_witness(
    setup: &SemanticSetup,
    binder: &RootBinder<'_>,
    slot: crate::SemanticHiddenCardSlot,
    length: usize,
) -> Result<ObjectId, SimulationError> {
    use SimulationError::InvalidObservation;
    let engine = setup.engine();
    let zone = engine.objects_in(engine.location(slot.zone, Some(slot.owner)));
    let hand_cards;
    let zone = if slot.zone == ZoneKind::Hand {
        hand_cards = crate::game::analysis::semantic_hidden_hand::cards(engine, slot.owner)
            .collect::<Vec<_>>();
        hand_cards.as_slice()
    } else {
        zone
    };
    let zone = zone.get(..length).ok_or(InvalidObservation)?;
    let object = match slot.zone {
        ZoneKind::Hand => zone.get(slot.index as usize),
        ZoneKind::Library => zone.iter().rev().nth(slot.index as usize),
        ZoneKind::Graveyard
        | ZoneKind::Battlefield
        | ZoneKind::Stack
        | ZoneKind::Exile
        | ZoneKind::Command
        | ZoneKind::Ante => None,
    }
    .copied()
    .ok_or(InvalidObservation)?;
    if binder.objects.values().any(|bound| *bound == object) {
        return Err(InvalidObservation);
    }
    Ok(object)
}

/// Moves each retained card whose snapshot's place is bound out of its
/// successor's place to the incarnation the snapshot describes.
fn stand_cards<'a>(
    setup: &mut SemanticSetup,
    cards: &mut Vec<PendingCard<'a>>,
    standing: &mut Standing<'a>,
    resolving: Option<SemanticSnapshotHandle>,
    locations: &SemanticLocationBindings,
    binder: &mut RootBinder<'_>,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    let mut index = 0;
    while index < cards.len() {
        let pending = &cards[index];
        let (snapshot, successor, placed) = (pending.snapshot, pending.successor, pending.object);
        let initial = super::standing_damage::initial_row(snapshot);
        setup
            .stage(restore_visit_owner(
                setup.engine(),
                binder.graph,
                placed,
                snapshot.owner,
            )?)
            .map_err(setup_error)?;
        let away = match reconstruct_object_placement(
            setup.engine(),
            &initial,
            placed,
            locations,
            binder,
            Some(SemanticObjectReference::Snapshot(snapshot.handle)),
        ) {
            Err(Error::IncompleteKnowledge) => {
                index += 1;
                continue;
            }
            result => result?,
        };
        let engine = setup.engine();
        let home = match pending.home {
            Some(home) => home,
            None => witness_home(engine, placed, standing)?,
        };
        if matches!(successor, Successor::Retired { .. })
            && snapshot.representation.known().is_some_and(|card| {
                matches!(
                    card.substrate,
                    crate::state::CardSubstrate::Components {
                        arrangement: crate::state::ComponentArrangement::Melded { .. },
                        ..
                    }
                )
            })
        {
            // The canonical join already stands on the battlefield. Moving it
            // out and back would split the two cards before capturing the result.
            captures::apply_recorded(
                setup,
                snapshot,
                placed,
                locations,
                binder,
                Some((snapshot.handle, placed)),
            )?;
            standing.cards.push(cards.remove(index).stand(placed, home));
            continue;
        }
        let mut batch = engine
            .construction_batch(&[ZoneChangeRequest::move_to(
                placed,
                engine.state.active_game_id(),
                away.location,
                resolving::visit_placement(engine, away.location),
                away.role.clone(),
            )
            .with_counters(away.counters)
            .with_restoration()])
            .map_err(|_| Error::Construction)?;
        // The incarnation stands as it was recorded, not as a permanent that
        // has just entered: its tap epoch and combat designations are the
        // snapshot's.
        let standing_state = &mut batch.transitions[0].successors[0].object;
        standing_state.role = away.role;
        standing_state.keyword_counter_stamps = away.keyword_counter_stamps;
        super::foretell::restore(engine, snapshot, standing_state, binder)?;
        // A perpetual record rides the move from the card's present place.
        // The snapshot states the designations of this incarnation.
        standing_state
            .designations
            .retain(|row| !crate::state::perpetual::is_record(row.kind));
        let object = standing_state.id;
        // A record can name an object that this loop restores later, such as a
        // land that left after the creature that it paid for.
        let designations = match root_designations(
            engine,
            &initial.designations,
            binder,
            Some((snapshot.handle, object)),
        ) {
            Err(Error::IncompleteKnowledge) => {
                index += 1;
                continue;
            }
            result => result?,
        };
        setup
            .stage(vec![MagicEventKind::ZoneChanged(batch)])
            .map_err(setup_error)?;
        set_row_face(setup, snapshot, object)?;
        if !designations.is_empty() {
            setup
                .stage(vec![MagicEventKind::ObjectDesignationsChanged {
                    object,
                    before: crate::state::SharedDesignationSet::new(),
                    after: designations.into(),
                }])
                .map_err(setup_error)?;
        }
        if resolving == Some(snapshot.handle) {
            resolving::start_departing(setup, object, binder)?;
        }
        standing.cards.push(cards.remove(index).stand(object, home));
    }
    Ok(())
}

fn witness_home(
    engine: &MagicEngine,
    object: ObjectId,
    standing: &mut Standing<'_>,
) -> Result<Home, SimulationError> {
    use SimulationError::Construction;
    let query = engine.rules_query();
    let home = query.object(object).ok_or(Construction)?.location;
    let region = query
        .active_game()
        .regions
        .get(home.region)
        .ok_or(Construction)?;
    let place = standing.order.entry(home.region).or_insert_with(|| {
        region
            .loose_objects
            .iter()
            .enumerate()
            .map(|(place, object)| (*object, place))
            .collect()
    });
    Ok(Home {
        location: home,
        position: Some(*place.get(&object).ok_or(Construction)?),
    })
}

/// Retires each standing card whose relations are bound back to its place,
/// capturing its snapshot as recorded.
fn retire_cards<'a>(
    setup: &mut SemanticSetup,
    standing: &mut Standing<'a>,
    pending: &mut Vec<PendingCard<'a>>,
    locations: &SemanticLocationBindings,
    binder: &mut RootBinder<'_>,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    let mut index = 0;
    while index < standing.cards.len() {
        let card = &standing.cards[index];
        if binder.graph.snapshots.iter().any(|capture| {
            capture.incarnation == card.snapshot.incarnation
                && capture.handle != card.snapshot.handle
                && !binder.snapshots.contains_key(&capture.handle)
        }) {
            index += 1;
            continue;
        }
        let restoration = if binder
            .graph
            .snapshots
            .iter()
            .filter(|capture| capture.incarnation == card.snapshot.incarnation)
            .count()
            > 1
            || super::standing_damage::has_damage_sources(card.snapshot)
            || super::standing_damage::has_attachment_information(card.snapshot)
        {
            // Two creatures that destroyed each other with deathtouch hold
            // each other as the source of that damage, so neither can wait
            // for the other to retire.
            binder.standing = standing
                .cards
                .iter()
                .map(|other| (other.snapshot.handle, other.object))
                .collect();
            let restored = captures::apply_recorded(
                setup,
                card.snapshot,
                card.object,
                locations,
                binder,
                Some((card.snapshot.handle, card.object)),
            );
            binder.standing.clear();
            restored
        } else {
            // The temporary witness was moved into this incarnation from
            // another zone. Restore its copy state before the departure
            // captures the historical object.
            captures::copy_state(setup, card.snapshot, card.object, binder)
        };
        match restoration {
            Err(Error::IncompleteKnowledge) => {
                index += 1;
                continue;
            }
            result => result?,
        }
        match relations(setup.engine(), card.snapshot, card.object, standing, binder) {
            Err(Error::IncompleteKnowledge) => {
                index += 1;
                continue;
            }
            result => {
                result?;
            }
        }
        if let Some(&snapshot) = card.remaining.front() {
            // Keep the witness outside its final location between visits. No
            // intermediate occurrence receives the current recipient handle.
            let (object, retained) = indirect_departure(setup, card, standing, binder)?;
            let mut card = standing.cards.remove(index);
            card.remaining.pop_front();
            binder.snapshots.insert(card.snapshot.handle, retained);
            pending.push(PendingCard {
                snapshot,
                remaining: card.remaining,
                successor: card.successor,
                object,
                home: Some(card.home),
            });
            continue;
        }
        let engine = setup.engine();
        if matches!(
            card.successor,
            Successor::Independent { .. } | Successor::Retired { .. } | Successor::Opaque { .. }
        ) {
            retire_independent(setup, standing, index, binder)?;
            continue;
        }
        let (back, expected_capture) = match return_role(engine, card, locations, binder) {
            Err(Error::IncompleteKnowledge) => {
                index += 1;
                continue;
            }
            result => result?,
        };
        if back.location != card.home.location {
            return Err(Error::Construction);
        }
        let placement = return_order(engine, card.home, standing)?;
        let indirect = standing.indirect.contains(&card.snapshot.handle);
        let (moving, earlier) = if indirect {
            let (object, retained) = indirect_departure(setup, card, standing, binder)?;
            (object, Some(retained))
        } else {
            (card.object, None)
        };
        super::designations::choose_before_leaving(
            setup,
            &card.snapshot.designations,
            moving,
            binder,
        )?;
        let engine = setup.engine();
        let mut batch = engine
            .construction_batch(&[ZoneChangeRequest::move_to(
                moving,
                engine.state.active_game_id(),
                back.location,
                placement,
                back.role,
            )
            .with_counters(back.counters)
            .with_restoration()])
            .map_err(|_| Error::Construction)?;
        let transition = &mut batch.transitions[0];
        transition.successors[0].object.keyword_counter_stamps = back.keyword_counter_stamps;
        let retained = if let Some(retained) = earlier {
            retained
        } else {
            retain_as_recorded(
                engine,
                &mut transition.last_known,
                card.snapshot,
                standing,
                binder,
            )?;
            transition.last_known.id
        };
        if expected_capture.is_some_and(|expected| expected != retained) {
            return Err(Error::Construction);
        }
        if let Successor::Public(row) = card.successor {
            super::foretell::restore(engine, row, &mut transition.successors[0].object, binder)?;
        }
        let successor = transition.successors[0].object.id;
        let owner_events =
            restore_visit_owner(engine, binder.graph, moving, card.successor.owner())?;
        let card = standing.cards.remove(index);
        binder.snapshots.insert(card.snapshot.handle, retained);
        if let Some(handle) = card.successor.handle() {
            binder.objects.insert(handle, successor);
        }
        if let Some(position) = card.home.position
            && let Some(order) = standing.order.get_mut(&card.home.location.region)
        {
            order.insert(successor, position);
        }
        let mut mutations = vec![MagicEventKind::ZoneChanged(batch)];
        mutations.extend(owner_events);
        setup.stage(mutations).map_err(setup_error)?;
        if let Successor::Public(row) = card.successor {
            set_row_face(setup, row, successor)?;
        }
    }
    Ok(())
}

fn restore_visit_owner(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    object: ObjectId,
    owner: PlayerId,
) -> Result<Vec<MagicEventKind>, SimulationError> {
    if engine.owner(object) == Some(owner) {
        return Ok(Vec::new());
    }
    // Ante effects can change a physical card's owner between retained visits.
    // A single physical witness proves which component changes owner.
    if !graph.ante_enabled()
        || !graph.players.iter().any(|player| player.id == owner)
        || !engine.state.objects().get(object).is_some_and(|row| {
            row.representation
                .card_like()
                .is_some_and(|card| card.components().len() == 1)
        })
    {
        return Err(SimulationError::InvalidObservation);
    }
    crate::game::object_owner::change(engine, &crate::state::TargetRef::Object(object), owner)
        .map_err(|_| SimulationError::InvalidObservation)
}

fn return_role(
    engine: &MagicEngine,
    card: &StandingCard<'_>,
    locations: &SemanticLocationBindings,
    binder: &mut RootBinder<'_>,
) -> Result<(super::super::ObjectPlacement, Option<LastKnownId>), SimulationError> {
    match card.successor {
        Successor::Public(row) => {
            let reconstruct = |binder: &mut RootBinder<'_>| {
                reconstruct_placement_with_owner(
                    engine,
                    row,
                    (card.object, card.snapshot.owner),
                    locations,
                    binder,
                    Some(SemanticObjectReference::Present(row.handle)),
                )
            };
            match reconstruct(binder) {
                Err(SimulationError::IncompleteKnowledge) => {}
                other => return other.map(|placement| (placement, None)),
            }
            // A recast can spend mana from the incarnation this transition will
            // retire. Its receipt and that capture enter the same zone event.
            let capture = LastKnownId::from_index(
                u32::try_from(engine.state.last_known.len())
                    .map_err(|_| SimulationError::WorkBudget)?,
            );
            if binder
                .snapshots
                .insert(card.snapshot.handle, capture)
                .is_some()
            {
                return Err(SimulationError::InvalidObservation);
            }
            let result = reconstruct(binder);
            binder.snapshots.remove(&card.snapshot.handle);
            result.map(|placement| (placement, Some(capture)))
        }
        Successor::Private {
            owner,
            definition,
            zone,
            ..
        } => private_placement(
            engine,
            card.home.location,
            card.object,
            owner,
            definition,
            zone,
            card.snapshot.owner,
        )
        .map(|placement| (placement, None)),
        Successor::Hidden {
            slot, definition, ..
        } => private_placement(
            engine,
            card.home.location,
            card.object,
            slot.owner,
            definition,
            slot.zone,
            card.snapshot.owner,
        )
        .map(|placement| (placement, None)),
        Successor::Independent { .. } | Successor::Retired { .. } | Successor::Opaque { .. } => {
            Err(SimulationError::Construction)
        }
    }
}

fn return_order(
    engine: &MagicEngine,
    home: Home,
    standing: &Standing<'_>,
) -> Result<RegionPlacement, SimulationError> {
    use SimulationError as Error;
    let Some(position) = home.position else {
        // Spells from reserved witnesses are sorted once the full stack stands.
        return Ok(RegionPlacement::Top);
    };
    let order = standing
        .order
        .get(&home.location.region)
        .ok_or(Error::Construction)?;
    let place = engine
        .rules_query()
        .active_game()
        .regions
        .get(home.location.region)
        .ok_or(Error::Construction)?
        .loose_objects
        .iter()
        .filter(|object| order.get(object).is_some_and(|place| *place < position))
        .count();
    Ok(RegionPlacement::Position(
        u32::try_from(place).map_err(|_| Error::WorkBudget)?,
    ))
}

/// Capture the historical incarnation through the canonical zone reducer,
/// without inventing a current physical successor.
fn retire_independent(
    setup: &mut SemanticSetup,
    standing: &mut Standing<'_>,
    index: usize,
    binder: &mut RootBinder<'_>,
) -> Result<(), SimulationError> {
    let card = &standing.cards[index];
    super::designations::choose_before_leaving(
        setup,
        &card.snapshot.designations,
        card.object,
        binder,
    )?;
    let engine = setup.engine();
    let mut batch = engine
        .construction_batch(&[ZoneChangeRequest::retire(card.object)])
        .map_err(|_| SimulationError::Construction)?;
    let transition = &mut batch.transitions[0];
    retain_as_recorded(
        engine,
        &mut transition.last_known,
        card.snapshot,
        standing,
        binder,
    )?;
    let retained = transition.last_known.id;
    let removed = if matches!(card.successor, Successor::Retired { .. }) {
        transition
            .last_known
            .object
            .representation
            .card_like()
            .map(|card| card.components().to_vec())
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    setup
        .stage(vec![MagicEventKind::ZoneChanged(batch)])
        .map_err(setup_error)?;
    setup
        .forget_outside_components(&removed)
        .map_err(setup_error)?;
    let card = standing.cards.remove(index);
    binder.snapshots.insert(card.snapshot.handle, retained);
    Ok(())
}

fn private_placement(
    engine: &MagicEngine,
    home: ObjectLocation,
    object: ObjectId,
    owner: PlayerId,
    definition: vizier_content_magic::CardDefId,
    zone: ZoneKind,
    expected_witness_owner: PlayerId,
) -> Result<super::super::ObjectPlacement, SimulationError> {
    let query = engine.rules_query();
    let region = query
        .active_game()
        .regions
        .get(home.region)
        .ok_or(SimulationError::Construction)?;
    if region.configuration().kind != zone
        || home != engine.location(zone, Some(owner))
        || engine.card_definition(object) != Some(definition)
        || engine.owner(object) != Some(expected_witness_owner)
    {
        return Err(SimulationError::InvalidObservation);
    }
    Ok(super::super::ObjectPlacement {
        location: home,
        role: ObjectRole::ZoneCard,
        counters: BTreeMap::new(),
        keyword_counter_stamps: None,
    })
}

fn ready_live_tokens(
    setup: &mut SemanticSetup,
    pending: &mut VecDeque<(usize, Row<'_>)>,
    locations: &SemanticLocationBindings,
    binder: &mut RootBinder<'_>,
) -> Result<(), SimulationError> {
    while let Some(&(index, row)) = pending.front() {
        // A record of the token can name the token, such as the mark of an
        // ability that triggers only once each turn (rule 603.2h).
        let next = setup
            .engine()
            .state
            .objects()
            .next_ids_with_limit(1, crate::MAXIMUM_LIVE_ARENA_ENTRIES)
            .map_err(|_| SimulationError::WorkBudget)?[0];
        binder.objects.insert(row.handle, next);
        match token_object(setup.engine(), row, locations, binder) {
            Err(SimulationError::IncompleteKnowledge) => {
                binder.objects.remove(&row.handle);
                break;
            }
            result => {
                result?;
            }
        }
        let index = u32::try_from(index).map_err(|_| SimulationError::WorkBudget)?;
        let object = create_token(
            setup,
            row,
            RegionPlacement::Position(index),
            locations,
            binder,
        )?;
        binder.objects.insert(row.handle, object);
        pending.pop_front();
    }
    Ok(())
}

/// Stand departed tokens, spell copies and dungeons without opening
/// inventory witnesses.
fn stand_departed_derived_objects<'a>(
    setup: &mut SemanticSetup,
    pending: &mut Vec<&'a SemanticSnapshotIdentity>,
    standing: &mut Standing<'a>,
    resolving: Option<SemanticSnapshotHandle>,
    locations: &SemanticLocationBindings,
    binder: &mut RootBinder<'_>,
) -> Result<(), SimulationError> {
    let mut index = 0;
    while index < pending.len() {
        let snapshot = pending[index];
        let initial = super::standing_damage::initial_row(snapshot);
        // As a live token, it can carry a record that names itself.
        let next = setup
            .engine()
            .state
            .objects()
            .next_ids_with_limit(1, crate::MAXIMUM_LIVE_ARENA_ENTRIES)
            .map_err(|_| SimulationError::WorkBudget)?[0];
        binder.standing.insert(snapshot.handle, next);
        let result = if initial.representation.is_token() {
            create_token(setup, &initial, RegionPlacement::Top, locations, binder)
        } else {
            super::derived::create_departed(setup, &initial, locations, binder)
        };
        binder.standing.clear();
        let object = match result {
            Err(SimulationError::IncompleteKnowledge) => {
                index += 1;
                continue;
            }
            result => result?,
        };
        if resolving == Some(snapshot.handle) {
            resolving::start_departing(setup, object, binder)?;
        }
        standing.cards.push(StandingCard {
            snapshot,
            successor: Successor::Opaque {
                owner: snapshot.owner,
            },
            object,
            home: Home {
                location: locations.location(&snapshot.location)?,
                position: None,
            },
            remaining: VecDeque::new(),
        });
        pending.remove(index);
    }
    Ok(())
}

/// A snapshot's recorded relations over this root's objects, its own
/// endpoint being `own`, the incarnation it retires. Another snapshot is the
/// incarnation it retired, or stands as. A snapshot that died blocking or
/// enchanted keeps what it was related to; an endpoint not yet bound waits
/// for its row.
pub(super) fn relations(
    engine: &MagicEngine,
    snapshot: &SemanticSnapshotIdentity,
    own: ObjectId,
    standing: &Standing<'_>,
    binder: &RootBinder<'_>,
) -> Result<Vec<RelationSnapshot>, SimulationError> {
    snapshot
        .relations
        .iter()
        .map(|relation| {
            relation.try_map_endpoints(|endpoint| {
                Ok(match endpoint {
                    RelationEndpoint::Object(SemanticObjectReference::Snapshot(handle))
                        if *handle == snapshot.handle =>
                    {
                        RelationEndpoint::Object(own)
                    }
                    RelationEndpoint::Object(SemanticObjectReference::Snapshot(handle)) => {
                        RelationEndpoint::Object(
                            binder
                                .snapshots
                                .get(handle)
                                .and_then(|id| engine.rules_query().last_known(*id))
                                .map(|known| known.object.id)
                                .or_else(|| standing.object(*handle))
                                .ok_or(SimulationError::IncompleteKnowledge)?,
                        )
                    }
                    RelationEndpoint::Object(SemanticObjectReference::Present(handle)) => {
                        RelationEndpoint::Object(
                            *binder
                                .objects
                                .get(handle)
                                .ok_or(SimulationError::IncompleteKnowledge)?,
                        )
                    }
                    RelationEndpoint::Player(player) => RelationEndpoint::Player(*player),
                    RelationEndpoint::Component(_)
                    | RelationEndpoint::Team(_)
                    | RelationEndpoint::Region(_)
                    | RelationEndpoint::Effect(_) => {
                        return Err(SimulationError::InvalidObservation);
                    }
                })
            })
        })
        .collect()
}

/// Stand identity-free departed occurrences until all their recorded captures
/// and relations are bound, then use the same production retirement owner.
fn stand_opaque<'a>(
    setup: &mut SemanticSetup,
    pending: &mut Vec<&'a SemanticSnapshotIdentity>,
    standing: &mut Standing<'a>,
    resolving: Option<SemanticSnapshotHandle>,
    locations: &SemanticLocationBindings,
    binder: &mut RootBinder<'_>,
) -> Result<(), SimulationError> {
    let mut index = 0;
    while index < pending.len() {
        let snapshot = pending[index];
        let object = match opaque::object(setup.engine(), snapshot, locations, binder) {
            Err(SimulationError::IncompleteKnowledge) => {
                index += 1;
                continue;
            }
            result => result?,
        };
        let id = object.id;
        let home = object.location;
        let placement = resolving::visit_placement(setup.engine(), home);
        setup
            .stage(vec![MagicEventKind::ObjectCreated {
                object: Box::new(object),
                placement,
            }])
            .map_err(setup_error)?;
        if resolving == Some(snapshot.handle) {
            resolving::start_departing(setup, id, binder)?;
        }
        standing.cards.push(StandingCard {
            snapshot,
            successor: Successor::Opaque {
                owner: snapshot.owner,
            },
            object: id,
            home: Home {
                location: home,
                position: None,
            },
            remaining: VecDeque::new(),
        });
        pending.remove(index);
    }
    Ok(())
}

#[path = "semantic_root_meld_history.rs"]
mod meld_history;

/// Preserve an indirect physical association without making its last move the
/// recorded incarnation's departure. Setup uses the ordinary zone reducer;
/// this extra unobserved incarnation grants no recipient identity.
fn indirect_departure(
    setup: &mut SemanticSetup,
    card: &StandingCard<'_>,
    standing: &Standing<'_>,
    binder: &mut RootBinder<'_>,
) -> Result<(ObjectId, crate::state::LastKnownId), SimulationError> {
    let engine = setup.engine();
    let query = engine.rules_query();
    let source = query
        .object(card.object)
        .ok_or(SimulationError::Construction)?;
    let zone = query
        .active_game()
        .regions
        .get(source.location.region)
        .ok_or(SimulationError::Construction)?
        .kind;
    let intermediate = if zone == ZoneKind::Exile {
        engine.location(ZoneKind::Graveyard, Some(card.snapshot.owner))
    } else {
        engine.location(ZoneKind::Exile, None)
    };
    let mut batch = engine
        .construction_batch(&[ZoneChangeRequest::move_to(
            card.object,
            engine.state.active_game_id(),
            intermediate,
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .map_err(|_| SimulationError::Construction)?;
    let [transition] = batch.transitions.as_mut_slice() else {
        return Err(SimulationError::Construction);
    };
    let [successor] = transition.successors.as_slice() else {
        return Err(SimulationError::IncompleteKnowledge);
    };
    let next = successor.object.id;
    retain_as_recorded(
        engine,
        &mut transition.last_known,
        card.snapshot,
        standing,
        binder,
    )?;
    let retained = transition.last_known.id;
    setup
        .stage(vec![MagicEventKind::ZoneChanged(batch)])
        .map_err(setup_error)?;
    Ok((next, retained))
}
