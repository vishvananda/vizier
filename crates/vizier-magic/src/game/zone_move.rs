use super::query::RulesQuery;
use std::collections::BTreeMap;

use vizier_core::{ObjectId, PlayerId};

use super::{EngineFault, MagicEngine};
use crate::state::{
    CardSubstrate, CommittedEvent, EvaluatedZoneMove, LOYALTY_COUNTER, MagicEventKind,
    ObjectLocation, ObjectRole, RegionPlacement, Representation, TargetRef, VirtualObjectKind,
    ZoneChangeRequest, ZoneDestination, ZoneKind, ZoneMoveReason, ZoneSuccessor, ZoneTransition,
};

/// The first successor at the requested destination for each matching move.
/// Read the staged event receipts so replaced moves cannot grant eligibility.
pub(super) fn committed_arrivals<'a>(
    events: &'a [CommittedEvent],
    origins: &'a [ObjectId],
    destination: ObjectLocation,
) -> impl Iterator<Item = (&'a ZoneTransition, &'a ZoneSuccessor)> {
    events
        .iter()
        .filter_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(batch) => Some(batch.transitions.as_slice()),
            _ => None,
        })
        .flatten()
        .filter(|transition| origins.contains(&transition.old_object))
        .filter_map(move |transition| {
            let arrival = transition
                .successors
                .iter()
                .find(|arrival| arrival.to.location == destination)?;
            Some((transition, arrival))
        })
}

/// Every successful successor at the destination, including every component
/// of a split or melded object. The event receipt, not object lineage,
/// determines the result; replacement redirects do not appear here.
pub(super) fn committed_all_arrivals<'a>(
    events: &'a [CommittedEvent],
    origins: &'a [ObjectId],
    destination: ObjectLocation,
) -> impl Iterator<Item = (&'a ZoneTransition, &'a ZoneSuccessor)> {
    events
        .iter()
        .filter_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(batch) => Some(batch.transitions.as_slice()),
            _ => None,
        })
        .flatten()
        .filter(move |transition| origins.contains(&transition.old_object))
        .flat_map(move |transition| {
            transition
                .successors
                .iter()
                .filter(move |arrival| arrival.to.location == destination)
                .map(move |arrival| (transition, arrival))
        })
}

/// Capture the exact new incarnations from a committed selected group. A
/// selected object can split into several arrivals; redirects and prevented
/// moves contribute none. Duplicate or over-bound references fail closed.
pub(super) fn captured_committed_arrivals(
    events: &[CommittedEvent],
    origins: &[ObjectId],
    destination: ObjectLocation,
) -> Option<Vec<crate::state::ObjectReference>> {
    let unique: std::collections::BTreeSet<_> = origins.iter().copied().collect();
    if unique.len() != origins.len()
        || origins.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
    {
        return None;
    }
    capture_unique_arrival_ids(
        committed_all_arrivals(events, origins, destination).map(|(_, arrival)| arrival.object.id),
    )
}

fn capture_unique_arrival_ids(
    ids: impl IntoIterator<Item = ObjectId>,
) -> Option<Vec<crate::state::ObjectReference>> {
    let mut seen = std::collections::BTreeSet::new();
    let mut captured = Vec::new();
    for id in ids {
        if !seen.insert(id) || captured.len() == usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
            return None;
        }
        captured.push(crate::state::ObjectReference::Live(id));
    }
    Some(captured)
}

pub(super) fn plan<'a>(
    engine: impl Into<RulesQuery<'a>>,
    target: &TargetRef,
    destination: ObjectLocation,
    controller: PlayerId,
) -> Result<Option<ZoneChangeRequest>, EngineFault> {
    plan_with_overrides(engine, target, destination, controller, false, None, None)
}

pub(super) fn plan_in_owner_library<'a>(
    engine: impl Into<RulesQuery<'a>>,
    target: &TargetRef,
    destination: ObjectLocation,
    controller: PlayerId,
    edge: crate::state::LibraryEdge,
) -> Result<Option<ZoneChangeRequest>, EngineFault> {
    use crate::state::{LibraryEdge, LibraryPlacementEvidence, LibraryPlacementOrder};

    let engine = engine.into();
    let object = super::object_target(target)?;
    let Some(owner) = engine.owner(object) else {
        return Ok(None);
    };
    if destination != engine.location(ZoneKind::Library, Some(owner)) {
        return Err(EngineFault::ProgramEvaluation);
    }
    let Some(mut request) = plan(engine, target, destination, controller)? else {
        return Ok(None);
    };
    let ZoneDestination::Move { placement, .. } = &mut request.destination else {
        return Err(EngineFault::ProgramEvaluation);
    };
    *placement = match edge {
        LibraryEdge::Top => RegionPlacement::Top,
        LibraryEdge::Bottom => RegionPlacement::Bottom,
    };
    Ok(Some(request.with_library_placement(
        LibraryPlacementEvidence {
            edge,
            order: LibraryPlacementOrder::Public,
        },
    )))
}

/// Put the object `from_top`th from the top of its owner's library, or on the
/// bottom of a library with fewer cards than that (rule 401.7). The position
/// carries no public edge evidence, so a recipient learns membership only.
pub(super) fn plan_from_library_top<'a>(
    engine: impl Into<RulesQuery<'a>>,
    target: &TargetRef,
    destination: ObjectLocation,
    controller: PlayerId,
    from_top: u32,
) -> Result<Option<ZoneChangeRequest>, EngineFault> {
    let engine = engine.into();
    let object = super::object_target(target)?;
    let Some(owner) = engine.owner(object) else {
        return Ok(None);
    };
    if destination != engine.location(ZoneKind::Library, Some(owner)) {
        return Err(EngineFault::ProgramEvaluation);
    }
    let Some(mut request) = plan(engine, target, destination, controller)? else {
        return Ok(None);
    };
    let ZoneDestination::Move { placement, .. } = &mut request.destination else {
        return Err(EngineFault::ProgramEvaluation);
    };
    // Library positions count from the bottom, and `length` is the top.
    let above =
        usize::try_from(from_top.saturating_sub(1)).map_err(|_| EngineFault::ProgramEvaluation)?;
    // A card that is in this library already is taken out before it is put
    // back, so the others are one fewer.
    let library = engine.objects_in(destination);
    let others = library.len() - usize::from(library.contains(&object));
    let position = others.saturating_sub(above);
    *placement = RegionPlacement::Position(
        u32::try_from(position).map_err(|_| EngineFault::ProgramEvaluation)?,
    );
    Ok(Some(request))
}

pub(super) fn plan_with_face<'a>(
    engine: impl Into<RulesQuery<'a>>,
    target: &TargetRef,
    destination: ObjectLocation,
    controller: PlayerId,
    face: vizier_content_magic::FaceDefId,
    tapped: bool,
) -> Result<Option<ZoneChangeRequest>, EngineFault> {
    Ok(plan_with_overrides(
        engine,
        target,
        destination,
        controller,
        tapped,
        None,
        Some(face),
    )?
    .map(|request| request.with_face(face)))
}

pub(super) fn plan_with_tapped<'a>(
    engine: impl Into<RulesQuery<'a>>,
    target: &TargetRef,
    destination: ObjectLocation,
    controller: PlayerId,
    tapped: bool,
) -> Result<Option<ZoneChangeRequest>, EngineFault> {
    plan_with_overrides(engine, target, destination, controller, tapped, None, None)
}

pub(super) fn plan_land_entry<'a>(
    engine: impl Into<RulesQuery<'a>>,
    target: &TargetRef,
    destination: ObjectLocation,
    controller: PlayerId,
    timestamp: crate::state::Timestamp,
    face: Option<vizier_content_magic::FaceDefId>,
) -> Result<Option<ZoneChangeRequest>, EngineFault> {
    let engine = engine.into();
    // A card exiled face down is read and played by its face.
    let hidden = match target {
        TargetRef::Object(object) => engine
            .object(*object)
            .and_then(|state| state.representation.card_like())
            .filter(|card| card.face.face_down.is_some())
            .map(|card| card.face.face),
        TargetRef::Player(_) | TargetRef::Team(_) => None,
    };
    Ok(plan_with_overrides(
        engine,
        target,
        destination,
        controller,
        false,
        Some(timestamp),
        face.or(hidden),
    )?
    // A card exiled face down is played face up (rule 406.3).
    .map(|request| request.with_face_down(None))
    .map(|request| match face {
        Some(face) => request.with_modal_face(face),
        None => request,
    }))
}

/// Read the destination rule without planning an arrival or applying replacements.
pub(super) fn can_move_to(
    query: RulesQuery<'_>,
    object: ObjectId,
    destination: ObjectLocation,
    controller: PlayerId,
) -> Result<bool, EngineFault> {
    if query.object(object).is_none() {
        return Ok(false);
    }
    permits_destination(
        query,
        object,
        destination_kind(query, destination)?,
        controller,
        None,
    )
}

fn destination_kind(
    query: RulesQuery<'_>,
    destination: ObjectLocation,
) -> Result<ZoneKind, EngineFault> {
    query
        .active_game()
        .regions
        .get(destination.region)
        .map(|region| region.kind)
        .ok_or(EngineFault::ZoneChange)
}

fn permits_destination(
    query: RulesQuery<'_>,
    object: ObjectId,
    kind: ZoneKind,
    controller: PlayerId,
    face: Option<vizier_content_magic::FaceDefId>,
) -> Result<bool, EngineFault> {
    // A token that has left the battlefield cannot move again (CR 111.8).
    if query
        .object(object)
        .is_some_and(|object| object.is_token() && matches!(object.role, ObjectRole::ZoneCard))
    {
        return Ok(false);
    }
    match kind {
        ZoneKind::Battlefield => {
            Ok(!query.battlefield_entry_prohibited(object, controller, None, face)?)
        }
        ZoneKind::Ante => Ok(query.owner(object) == Some(controller)),
        ZoneKind::Stack => Ok(false),
        ZoneKind::Library
        | ZoneKind::Hand
        | ZoneKind::Graveyard
        | ZoneKind::Exile
        | ZoneKind::Command => Ok(true),
    }
}

fn plan_with_overrides<'a>(
    engine: impl Into<RulesQuery<'a>>,
    target: &TargetRef,
    destination: ObjectLocation,
    controller: PlayerId,
    enters_tapped: bool,
    timestamp_override: Option<crate::state::Timestamp>,
    selected_face: Option<vizier_content_magic::FaceDefId>,
) -> Result<Option<ZoneChangeRequest>, EngineFault> {
    let engine = engine.into();
    let object = &crate::game::object_target(target)?;
    if engine.object(*object).is_none() {
        return Ok(None);
    }
    let destination_kind = destination_kind(engine, destination)?;
    // A card goes to its owner's graveyard or hand, whichever one the
    // instruction names (CR 400.3). A move of several players' cards names one.
    let destination = match engine.owner(*object) {
        Some(owner) if matches!(destination_kind, ZoneKind::Graveyard | ZoneKind::Hand) => {
            engine.location(destination_kind, Some(owner))
        }
        Some(_) | None => destination,
    };
    if destination_kind == ZoneKind::Stack
        || (enters_tapped && destination_kind != ZoneKind::Battlefield)
    {
        return Err(EngineFault::ProgramEvaluation);
    }
    if destination_kind == ZoneKind::Command
        && let Some(abandoned) = crate::game::variant_deck::abandoned(engine, *object)?
    {
        return Ok(match abandoned {
            crate::game::variant_deck::Abandonment::Stays => None,
            crate::game::variant_deck::Abandonment::ToBottom(request) => Some(*request),
        });
    }
    if !permits_destination(engine, *object, destination_kind, controller, selected_face)? {
        return Ok(None);
    }
    let request = match destination_kind {
        ZoneKind::Battlefield => to_controller_battlefield(
            engine,
            *object,
            destination,
            controller,
            enters_tapped,
            timestamp_override,
            selected_face,
        )?,
        _ => ZoneChangeRequest::move_to(
            *object,
            engine.address().game,
            destination,
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        ),
    };
    Ok(Some(request))
}

pub(super) fn plan_evaluated<'a>(
    engine: impl Into<RulesQuery<'a>>,
    movement: &EvaluatedZoneMove,
) -> Result<Option<ZoneChangeRequest>, EngineFault> {
    let engine = engine.into();
    // An object that would enter under the control of a player who has left
    // the game stays where it is (rule 800.4b).
    if movement.destination == engine.location(ZoneKind::Battlefield, None)
        && !engine.player_is_playing(movement.controller)
    {
        return Ok(None);
    }
    plan_with_tapped(
        engine,
        &movement.target,
        movement.destination,
        movement.controller,
        movement.enters_tapped,
    )
}

/// The move of one card from a library by a mill (rule 701.17a). Every
/// engine path that mills builds the move here, so that observers can tell it
/// from the other moves to a graveyard.
pub(super) fn mill_request(
    card: ObjectId,
    game: crate::state::GameInstanceId,
    graveyard: ObjectLocation,
) -> ZoneChangeRequest {
    ZoneChangeRequest::move_to(
        card,
        game,
        graveyard,
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    )
    .with_reason(ZoneMoveReason::Mill)
}

/// A resolving object that mills moves the top cards of a library to the
/// graveyard of their owner. Those moves are its mill (rule 701.17a).
/// `ability` is the program of an ability that is carried out, also as a
/// permanent enters; without it the resolving object is asked.
pub(super) fn mark_mills(
    engine: &MagicEngine,
    ability: Option<vizier_content_magic::ProgramId>,
    requests: &mut [ZoneChangeRequest],
) -> Result<(), EngineFault> {
    let query = engine.rules_query();
    let mills = |request: &ZoneChangeRequest| {
        let (Some(owner), Some(card)) = (query.owner(request.object), query.object(request.object))
        else {
            return false;
        };
        request.reason == ZoneMoveReason::Ordinary
            && card.location == query.location(ZoneKind::Library, Some(owner))
            && matches!(&request.destination, ZoneDestination::Move { location, .. }
                if *location == query.location(ZoneKind::Graveyard, Some(owner)))
    };
    if !requests.iter().any(mills) {
        return Ok(());
    }
    let milling = match ability {
        Some(program) => super::resolution_evaluation::program_mills(engine, program)?,
        None => super::resolution_evaluation::resolving_mills(engine)?,
    };
    if !milling {
        return Ok(());
    }
    for request in requests {
        if mills(request) {
            request.reason = ZoneMoveReason::Mill;
        }
    }
    Ok(())
}

pub(super) fn plan_batch<'a>(
    engine: impl Into<RulesQuery<'a>>,
    moves: Vec<EvaluatedZoneMove>,
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    let engine = engine.into();
    let mut requests = Vec::with_capacity(moves.len());
    let mut first_move = BTreeMap::new();
    for movement in moves {
        let Some(request) = plan_evaluated(engine, &movement)? else {
            continue;
        };
        // Two operands of a simultaneous effect can name the same incarnation.
        if let Some(&index) = first_move.get(&request.object) {
            if requests[index] != request {
                return Err(EngineFault::ZoneChange);
            }
            continue;
        }
        first_move.insert(request.object, requests.len());
        requests.push(request);
    }
    Ok(requests)
}

fn to_controller_battlefield<'a>(
    engine: impl Into<RulesQuery<'a>>,
    object: ObjectId,
    destination: ObjectLocation,
    controller: PlayerId,
    enters_tapped: bool,
    timestamp_override: Option<crate::state::Timestamp>,
    selected_face: Option<vizier_content_magic::FaceDefId>,
) -> Result<ZoneChangeRequest, EngineFault> {
    let engine = engine.into();
    let can_contain_lands = engine
        .pack
        .catalog()
        .registries
        .card_types
        .id_for(vizier_content_magic::PermanentType::Land.oracle_name())
        .is_some();
    let is_land = if let Some(face) = selected_face {
        engine.pack.is_land_face(face)
    } else {
        can_contain_lands
            && engine
                .object_has_permanent_type(object, vizier_content_magic::PermanentType::Land)?
    };
    let rule_entry_tap = engine.entry_tap_selected_face(object, controller, None, selected_face)?;
    let land_abilities = if is_land {
        Some(engine.land_entry_abilities(object, controller, selected_face)?)
    } else {
        None
    };
    let abilities = land_abilities.clone().or_else(|| {
        let definition = engine.card_definition(object)?;
        let gained = super::modal_dfc_entry::gained(engine.object(object));
        if gained.is_empty() {
            let face = selected_face.or_else(|| engine.pack.default_face(definition).map(|f| f.id));
            if let Some(face) = face.and_then(|face| engine.pack.catalog().face(face)) {
                return Some(std::borrow::Cow::Borrowed(face.abilities.as_slice()));
            }
        }
        Some(std::borrow::Cow::Owned(
            selected_face
                .map_or_else(
                    || engine.pack.abilities(definition),
                    |face| engine.pack.abilities_of_face(face),
                )
                .into_iter()
                .map(|ability| ability.id)
                .chain(gained)
                .collect(),
        ))
    });
    // What the permanent keeps as it enters (rules 613.1f and 614.12).
    let abilities = abilities
        .map(|own| engine.entering_abilities(object, controller, None, selected_face, own))
        .transpose()?;
    let kept = abilities
        .as_deref()
        .filter(|_| engine.entry_abilities_may_be_lost().unwrap_or(true));
    let tapped_by_own = if let Some(kept) = kept {
        engine.entry_abilities_enter_tapped(object, kept, controller)?
    } else {
        let intrinsic = if let Some(abilities) = &land_abilities {
            engine.entry_abilities_enter_tapped(object, abilities, controller)?
        } else {
            match selected_face {
                Some(face) => {
                    engine.intrinsic_enters_tapped_selected_face(object, Some(face), controller)?
                }
                None => engine.intrinsic_enters_tapped(object, controller)?,
            }
        };
        // A land reads what it has gained with its other entry abilities.
        intrinsic
            || engine.entry_abilities_enter_tapped(
                object,
                &super::modal_dfc_entry::gained(engine.object(object)),
                controller,
            )?
    };
    let tapped = rule_entry_tap.apply(enters_tapped || tapped_by_own);
    let mut counters = match abilities {
        Some(abilities) => {
            engine.entry_counters_for_abilities(&abilities, None, None, controller, Some(object))?
        }
        None => BTreeMap::new(),
    };
    if let Some(definition) = engine.card_definition(object) {
        if let Some(loyalty) = super::planeswalker_loyalty::initial_loyalty(
            engine.pack,
            definition,
            selected_face,
            None,
            None,
        )? && loyalty > crate::state::GameInt::ZERO
        {
            // A counter map holds no zero entry: a starting loyalty of X
            // is zero for a card that was not cast.
            counters.insert(LOYALTY_COUNTER, loyalty);
        }
        let defense = super::battle::initial_defense(engine.pack, definition, selected_face, None)?;
        super::battle::add_entry_counters(&mut counters, defense);
    }
    Ok(ZoneChangeRequest::move_to(
        object,
        engine.address().game,
        destination,
        RegionPlacement::Top,
        super::actions::permanent(
            controller,
            timestamp_override.unwrap_or_else(|| engine.next_timestamp()),
            tapped,
        ),
    )
    .with_counters(counters))
}

pub(super) fn to_graveyard<'a>(
    engine: impl Into<RulesQuery<'a>>,
    object: ObjectId,
    owner: PlayerId,
) -> Result<ZoneChangeRequest, EngineFault> {
    let engine = engine.into();
    if engine.owner(object) != Some(owner) {
        return Err(EngineFault::SpellOwner);
    }
    Ok(ZoneChangeRequest::move_to(
        object,
        engine.address().game,
        engine.location(ZoneKind::Graveyard, Some(owner)),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    ))
}

pub(super) fn spell_after_stack<'a>(
    engine: impl Into<RulesQuery<'a>>,
    object: ObjectId,
    owner: PlayerId,
) -> Result<ZoneChangeRequest, EngineFault> {
    let engine = engine.into();
    let value = engine.object(object).ok_or(EngineFault::StackObject)?;
    if !matches!(value.role, ObjectRole::Spell(_)) {
        return Err(EngineFault::StackObject);
    }
    let is_spell_copy = {
        matches!(
            &value.representation,
            Representation::CardLike(card_like)
                if matches!(
                    card_like.substrate,
                    CardSubstrate::Virtual {
                        kind: VirtualObjectKind::SpellCopy,
                        ..
                    }
                )
        )
    };
    if is_spell_copy {
        Ok(ZoneChangeRequest::retire(object))
    } else if matches!(&value.role, ObjectRole::Spell(spell)
        if spell.cast_via == crate::state::CastMethod::Alternative(super::cast_method::OFFER_BOTTOM_CAST))
    {
        if engine.owner(object) != Some(owner) {
            return Err(EngineFault::SpellOwner);
        }
        // Both the spell and its destination were public. A recipient
        // knows its new position until something obscures that edge.
        Ok(ZoneChangeRequest::move_to(
            object,
            engine.address().game,
            engine.location(ZoneKind::Library, Some(owner)),
            RegionPlacement::Bottom,
            ObjectRole::ZoneCard,
        )
        .with_library_placement(crate::state::LibraryPlacementEvidence {
            edge: crate::state::LibraryEdge::Bottom,
            order: crate::state::LibraryPlacementOrder::Public,
        }))
    } else if matches!(
        &value.role,
        ObjectRole::Spell(spell)
            if [
                super::flashback::FLASHBACK_CAST,
                super::cast_method::OFFER_EXILE_CAST,
            ]
            .map(crate::state::CastMethod::Alternative)
            .contains(&spell.cast_via) || filtered_exile(engine, object, spell)
    ) {
        Ok(ZoneChangeRequest::move_to(
            object,
            engine.address().game,
            engine.location(ZoneKind::Exile, None),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        ))
    } else {
        to_graveyard(engine, object, owner)
    }
}

// The restriction is checked on the spell as it leaves the stack, so a
// countered artifact and a permanent's later death remain ordinary moves.
fn filtered_exile(
    query: RulesQuery<'_>,
    object: ObjectId,
    spell: &crate::state::SpellState,
) -> bool {
    spell.cast_via == crate::state::CastMethod::Alternative(super::cast_method::FILTERED_EXILE_CAST)
        && spell.cast_from == query.location(ZoneKind::Graveyard, query.owner(object))
        && [query.pack.instant_type(), query.pack.sorcery_type()]
            .into_iter()
            .any(|kind| super::query::object_card_has_type(query, object, kind))
}

/// Whether another effect replaces the graveyard move of this spell,
/// such as the permission that let a player cast it.
/// That replacement applies only to a graveyard move. A self-replacement effect
/// that names another zone applies before it (rules 614.15 and 616.1a).
pub(super) fn replaces_graveyard(query: RulesQuery<'_>, object: ObjectId) -> bool {
    query.stack_spell(object).is_some_and(|spell| {
        matches!(
            spell.cast_via,
            crate::state::CastMethod::Alternative(
                super::cast_method::OFFER_EXILE_CAST | super::cast_method::OFFER_BOTTOM_CAST
            )
        ) || filtered_exile(query, object, spell)
    })
}

/// The move of a countered spell that an effect sends to another zone (rule
/// 701.6a). A countered ability and a copy of a spell go to no zone, and a
/// spell cast with flashback is exiled in any case (rule 702.34a).
pub(super) fn countered_to(
    query: RulesQuery<'_>,
    target: &TargetRef,
    ordinary: ZoneChangeRequest,
    destination: vizier_rules::CounterDestination,
) -> Result<ZoneChangeRequest, EngineFault> {
    use vizier_rules::CounterDestination as To;
    let target = crate::game::object_target(target)?;
    let owner = query.owner(target).ok_or(EngineFault::SpellOwner)?;
    // The ordinary move of a card goes to the graveyard of its owner.
    if ordinary != to_graveyard(query, target, owner)? && !replaces_graveyard(query, target) {
        return Ok(ordinary);
    }
    let (zone, player, placement) = match destination {
        To::Exile => (ZoneKind::Exile, None, RegionPlacement::Top),
        To::OwnersHand => (ZoneKind::Hand, Some(owner), RegionPlacement::Top),
        To::LibraryTop => (ZoneKind::Library, Some(owner), RegionPlacement::Top),
        To::LibraryBottom => (ZoneKind::Library, Some(owner), RegionPlacement::Bottom),
    };
    Ok(ZoneChangeRequest::move_to(
        target,
        query.address().game,
        query.location(zone, player),
        placement,
        ObjectRole::ZoneCard,
    ))
}

pub(super) fn counter_request(
    query: RulesQuery<'_>,
    target: &TargetRef,
) -> Result<Option<ZoneChangeRequest>, EngineFault> {
    counter_request_by(query, target, None)
}

/// Only a resolving spell identifies a countering spell. Abilities and
/// checks independent of any effect supply no spell (rule 701.6a).
pub(super) fn counter_request_by(
    query: RulesQuery<'_>,
    target: &TargetRef,
    countering_spell: Option<ObjectId>,
) -> Result<Option<ZoneChangeRequest>, EngineFault> {
    let target = crate::game::object_target(target)?;
    let Some(value) = query.object(target) else {
        return Ok(None);
    };
    match &value.role {
        ObjectRole::StackAbility(ability)
            if query
                .pack
                .catalog()
                .ability(ability.definition)
                .is_some_and(|definition| {
                    !definition
                        .traits
                        .contains(&vizier_content_magic::AbilityTrait::ManaAbility)
                }) =>
        {
            Ok(Some(ZoneChangeRequest::retire(target)))
        }
        ObjectRole::Spell(spell)
            if !spell.payment.payments.iter().any(|payment| {
                payment
                    .riders
                    .contains(&super::mana::UNCOUNTERABLE_SPELL_RIDER)
            }) && !super::spell_prohibition::spell_cant_be_countered(
                query,
                target,
                countering_spell,
            )? =>
        {
            let owner = query.owner(target).ok_or(EngineFault::SpellOwner)?;
            Ok(Some(spell_after_stack(query, target, owner)?))
        }
        _ => Ok(None),
    }
}

#[cfg(test)]
mod committed_capture_tests {
    use super::*;
    #[test]
    fn exact_arrival_capture_preserves_multiple_successors_and_rejects_duplicates() {
        let first = ObjectId::from_parts(1, 1);
        let second = ObjectId::from_parts(2, 1);
        assert_eq!(
            capture_unique_arrival_ids([first, second]),
            Some(vec![
                crate::state::ObjectReference::Live(first),
                crate::state::ObjectReference::Live(second),
            ])
        );
        assert_eq!(capture_unique_arrival_ids([first, first]), None);
        assert_eq!(capture_unique_arrival_ids([]), Some(Vec::new()));
    }
}
