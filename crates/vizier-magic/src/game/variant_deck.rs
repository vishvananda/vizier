//! Schemes, planes and their decks (rules 311, 314, 901 and 904). A deck is a
//! hidden region of the command zone. A face-up card is a card object in the
//! shared command region, where its abilities function (rules 901.7 and
//! 904.8). Work is linear in the objects of the shared command region, which
//! holds commanders, emblems, planes, schemes and conspiracies.

use super::EngineFault;
use super::query::RulesQuery;
use super::query_environment::RulesEnvironment;
use super::triggers::ObservedTrigger;
use crate::state::{
    LibraryEdit, LibraryEnd, LibraryReorder, MagicEventKind, MagicState, ObjectLocation,
    ObjectReference, ObjectRole, ObjectState, PendingTriggerOrigin, PerformedKeywordAction,
    RegionPlacement, RegionScope, ReorderedDeck, RulesSource, ZoneChangeRequest, ZoneKind,
};
use vizier_content_magic::{CardDefId, Layout};
use vizier_core::{ObjectId, PlayerId};

/// The definition of `object` when it is a scheme card.
pub(in crate::game) fn scheme(pack: &crate::CardPack, object: &ObjectState) -> Option<CardDefId> {
    let definition = object.representation.card_like()?.card_definition()?;
    (pack.catalog().card(definition)?.layout == Layout::Scheme).then_some(definition)
}

/// The definition of `object` when it is a plane card.
pub(in crate::game) fn plane(pack: &crate::CardPack, object: &ObjectState) -> Option<CardDefId> {
    let definition = object.representation.card_like()?.card_definition()?;
    (pack.catalog().card(definition)?.layout == Layout::Planar).then_some(definition)
}

/// The face-up scheme cards, in zone order.
pub(in crate::game) fn face_up(query: RulesQuery<'_>) -> impl Iterator<Item = ObjectId> + '_ {
    query
        .optional_location(ZoneKind::Command, None)
        .into_iter()
        .flat_map(move |location| query.objects_in(location))
        .copied()
        .filter(move |id| {
            query.object(*id).is_some_and(|object| {
                matches!(object.role, ObjectRole::ZoneCard) && scheme(query.pack, object).is_some()
            })
        })
}

/// The definition of `object` when it is a conspiracy card (rule 315).
pub(in crate::game) fn conspiracy(
    pack: &crate::CardPack,
    object: &ObjectState,
) -> Option<CardDefId> {
    // Rule 315.5b: the abilities of a face-down conspiracy do nothing.
    if crate::state::agenda::is_hidden(object) {
        return None;
    }
    let definition = object.representation.card_like()?.card_definition()?;
    crate::state::variant_deck::is_conspiracy(pack.catalog(), pack.catalog().card(definition)?)
        .then_some(definition)
}

/// The controller and the ability definition of a source in the command zone
/// that is no commander: an emblem, a face-up scheme, plane or conspiracy
/// (rules 114.4, 311.4, 314.5 and 315.5).
pub(in crate::game) fn command_source(
    query: RulesQuery<'_>,
    id: ObjectId,
) -> Option<(PlayerId, CardDefId)> {
    let object = query.object(id)?;
    match object.role {
        ObjectRole::Emblem { controller } => Some((
            controller,
            crate::state::emblem::object_template(query.pack, object)?,
        )),
        ObjectRole::ZoneCard => {
            let region = query.active_game().regions.get(object.location.region)?;
            (region.kind == ZoneKind::Command && region.scope == RegionScope::Shared)
                .then_some(())?;
            if let Some(definition) =
                scheme(query.pack, object).or_else(|| conspiracy(query.pack, object))
            {
                return Some((query.owner(id)?, definition));
            }
            let definition = plane(query.pack, object)?;
            Some((planar_controller(query)?, definition))
        }
        ObjectRole::Permanent(_)
        | ObjectRole::Spell(_)
        | ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_) => None,
    }
}

/// The owner of the deck that the region is.
pub(in crate::game) fn deck_owner(
    state: &MagicState,
    location: ObjectLocation,
) -> Option<PlayerId> {
    let region = super::query::active_game(state)
        .regions
        .get(location.region)?;
    match region.scope {
        RegionScope::Player(player) if region.kind == ZoneKind::Command => Some(player),
        RegionScope::Player(_)
        | RegionScope::Shared
        | RegionScope::Team(_)
        | RegionScope::Flow(_) => None,
    }
}

/// Rule 701.32b: the top card of the scheme deck of `player` moves off the
/// deck and turns face up. A player without a scheme deck, or with an empty
/// one, sets nothing in motion. A planar deck is in the same place, and its
/// cards stay there (rule 904.9 is only for schemes).
pub(in crate::game) fn set_in_motion(
    query: RulesQuery<'_>,
    player: PlayerId,
) -> Option<ZoneChangeRequest> {
    let deck = query.optional_location(ZoneKind::Command, Some(player))?;
    let top = *query.objects_in(deck).last()?;
    scheme(query.pack, query.object(top)?)?;
    Some(turn_face_up(query, top))
}

/// Whether the scheme is not ongoing (rule 314.6).
fn leaves_alone(query: RulesQuery<'_>, id: ObjectId) -> bool {
    let ongoing = query.pack.catalog().registries.supertypes.id_for("Ongoing");
    query
        .object(id)
        .and_then(|object| scheme(query.pack, object))
        .and_then(|definition| query.pack.default_face(definition))
        .is_some_and(|face| {
            ongoing.is_none_or(|ongoing| !face.type_line.supertypes.contains(&ongoing))
        })
}

/// What an instruction to abandon a face-up scheme does.
pub(in crate::game) enum Abandonment {
    /// The scheme is not ongoing and stays (rule 701.33a).
    Stays,
    ToBottom(Box<ZoneChangeRequest>),
}

/// A move of a face-up scheme to the command zone. Rule 701.33a: only an
/// ongoing scheme is abandoned, and nothing else moves a scheme there. `None`
/// means that the object is no face-up scheme.
pub(in crate::game) fn abandoned(
    query: RulesQuery<'_>,
    id: ObjectId,
) -> Result<Option<Abandonment>, EngineFault> {
    let face_up_scheme = command_source(query, id).is_some()
        && query
            .object(id)
            .is_some_and(|object| scheme(query.pack, object).is_some());
    if !face_up_scheme {
        return Ok(None);
    }
    if leaves_alone(query, id) {
        return Ok(Some(Abandonment::Stays));
    }
    bottom_of_deck(query, id).map(|request| Some(Abandonment::ToBottom(Box::new(request))))
}

/// Whether a triggered ability of a source that `is_source` names has
/// triggered and did not leave the stack yet.
fn ability_waits(
    query: RulesQuery<'_>,
    waiting: &[ObservedTrigger],
    is_source: impl Fn(&ObjectReference) -> bool,
) -> bool {
    waiting.iter().any(|trigger| is_source(&trigger.source))
        || query.active_flow().pending_triggers.iter().any(|trigger| {
            matches!(&trigger.origin, PendingTriggerOrigin::Card { source, .. }
                if is_source(source))
        })
        || query
            .objects_in(query.location(ZoneKind::Stack, None))
            .iter()
            .filter_map(|id| query.object(*id))
            .any(|object| {
                matches!(&object.role, ObjectRole::StackAbility(ability)
                    if is_source(&ability.source))
            })
}

/// Rule 314.7: an ability of a scheme that has triggered and did not leave the
/// stack yet keeps every non-ongoing scheme face up (rule 704.6e).
fn scheme_ability_waits(query: RulesQuery<'_>, waiting: &[ObservedTrigger]) -> bool {
    ability_waits(query, waiting, |source| match source {
        ObjectReference::Live(id) => query
            .object(*id)
            .is_some_and(|object| scheme(query.pack, object).is_some()),
        ObjectReference::LastKnown(_) => false,
    })
}

/// Whether the plane card is a phenomenon (rule 312).
fn is_phenomenon(query: RulesQuery<'_>, id: ObjectId) -> bool {
    query
        .object(id)
        .and_then(|object| plane(query.pack, object))
        .is_some_and(|definition| phenomenon_card(query.pack, definition))
}

fn phenomenon_card(pack: &crate::CardPack, definition: CardDefId) -> bool {
    let phenomenon = pack.catalog().registries.card_types.id_for("Phenomenon");
    pack.default_face(definition)
        .zip(phenomenon)
        .is_some_and(|(face, phenomenon)| face.type_line.card_types.contains(&phenomenon))
}

/// Whether the object is a card of a planar deck that is no phenomenon (rules
/// 311 and 312).
pub(in crate::game) fn is_plane_card(query: RulesQuery<'_>, id: ObjectId) -> bool {
    query
        .object(id)
        .and_then(|object| plane(query.pack, object))
        .is_some_and(|definition| !phenomenon_card(query.pack, definition))
}

/// Whether this move takes a face-up plane card, not a phenomenon, from the
/// shared command zone: a player planeswalks away from a plane (rule
/// 701.31b).
pub(in crate::game) fn leaves_a_face_up_plane(
    state: &MagicState,
    pack: &crate::CardPack,
    transition: &crate::state::ZoneTransition,
) -> bool {
    let shared_command = super::query::active_game(state)
        .regions
        .get(transition.from.location.region)
        .is_some_and(|region| {
            region.kind == ZoneKind::Command && matches!(region.scope, RegionScope::Shared)
        });
    shared_command
        && plane(pack, &transition.last_known.object)
            .is_some_and(|definition| !phenomenon_card(pack, definition))
}

/// Rule 704.6f: the planar controller planeswalks away from a face-up
/// phenomenon whose ability is no longer waiting. A planar deck without
/// another card leaves it face up: it could only be encountered again.
fn phenomenon_requests(
    query: RulesQuery<'_>,
    waiting: &[ObservedTrigger],
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    let done = face_up_planes(query).any(|id| {
        is_phenomenon(query, id)
            && !ability_waits(query, waiting, |source| {
                *source == ObjectReference::Live(id)
            })
    });
    let Some(player) = planar_controller(query).filter(|_| done) else {
        return Ok(Vec::new());
    };
    if query
        .optional_location(ZoneKind::Command, Some(player))
        .is_none_or(|deck| query.objects_in(deck).is_empty())
    {
        return Ok(Vec::new());
    }
    planeswalk(query, player)
}

/// Rule 704.6e: a face-up scheme that is not ongoing goes to the bottom of its
/// owner's deck. Rule 704.6f: a phenomenon that is done is left.
pub(in crate::game) fn state_based_requests(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    waiting: &[ObservedTrigger],
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    let query = queries.query(state);
    let done = face_up(query)
        .filter(|id| leaves_alone(query, *id))
        .collect::<Vec<_>>();
    let mut requests = phenomenon_requests(query, waiting)?;
    if !done.is_empty() && !scheme_ability_waits(query, waiting) {
        for id in done {
            requests.push(bottom_of_deck(query, id)?);
        }
    }
    Ok(requests)
}

/// Turns a face-up scheme face down on the bottom of its owner's deck.
pub(in crate::game) fn bottom_of_deck(
    query: RulesQuery<'_>,
    id: ObjectId,
) -> Result<ZoneChangeRequest, EngineFault> {
    let owner = query.owner(id).ok_or(EngineFault::CreatureOwner)?;
    let deck = query
        .optional_location(ZoneKind::Command, Some(owner))
        .ok_or(EngineFault::ZoneChange)?;
    Ok(ZoneChangeRequest::move_to(
        id,
        query.address().game,
        deck,
        RegionPlacement::Bottom,
        ObjectRole::ZoneCard,
    ))
}

/// Rules 311.5 and 901.6: the planar controller is the active player, or the
/// next player in turn order when the active player has left the game.
pub(in crate::game) fn planar_controller(query: RulesQuery<'_>) -> Option<PlayerId> {
    crate::state::variant_deck::planar_controller(
        query.magic_state(),
        query.address().game,
        query.active_flow().turn.player.id(),
    )
}

/// Rule 701.31b: each face-up plane goes to the bottom of its owner's planar
/// deck, then the top card of the deck of `player` turns face up. Only the
/// planar controller planeswalks (rule 701.31a), and only with a planar deck.
pub(in crate::game) fn planeswalk(
    query: RulesQuery<'_>,
    player: PlayerId,
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    if planar_controller(query) != Some(player) {
        return Ok(Vec::new());
    }
    let Some(deck) = query.optional_location(ZoneKind::Command, Some(player)) else {
        return Ok(Vec::new());
    };
    let Some(top) = query.objects_in(deck).last().copied() else {
        return turns_up_again(query, player);
    };
    if query
        .object(top)
        .and_then(|object| plane(query.pack, object))
        .is_none()
    {
        return Ok(Vec::new());
    }
    let mut requests = face_up_planes(query)
        .map(|id| bottom_of_deck(query, id))
        .collect::<Result<Vec<_>, _>>()?;
    requests.push(turn_face_up(query, top));
    Ok(requests)
}

/// Planeswalk to the named cards of the deck of `player` at once, and to no
/// other card. With `leave` the player planeswalks away from each face-up
/// card. Only the planar controller planeswalks (rule 701.31a).
pub(in crate::game) fn planeswalk_to(
    query: RulesQuery<'_>,
    player: PlayerId,
    cards: &[ObjectId],
    leave: bool,
    requests: &mut Vec<ZoneChangeRequest>,
) -> Result<(), EngineFault> {
    let Some(deck) = query.optional_location(ZoneKind::Command, Some(player)) else {
        return Ok(());
    };
    let held = query.objects_in(deck);
    let planes = cards
        .iter()
        .copied()
        .filter(|card| held.contains(card))
        .collect::<Vec<_>>();
    if planar_controller(query) != Some(player) || planes.is_empty() {
        return Ok(());
    }
    if leave {
        for id in face_up_planes(query) {
            requests.push(bottom_of_deck(query, id)?);
        }
    }
    requests.extend(planes.into_iter().map(|card| turn_face_up(query, card)));
    Ok(())
}

/// Rule 701.31b with a planar deck that holds no other card: the face-up
/// plane of `player` goes to the bottom of that deck and is its top card, so
/// it turns face up again as a new object. It stays in the command zone.
fn turns_up_again(
    query: RulesQuery<'_>,
    player: PlayerId,
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    if !face_up_planes(query).any(|id| query.owner(id) == Some(player)) {
        return Ok(Vec::new());
    }
    face_up_planes(query)
        .map(|id| {
            if query.owner(id) == Some(player) {
                Ok(turn_face_up(query, id))
            } else {
                bottom_of_deck(query, id)
            }
        })
        .collect()
}

fn face_up_planes(query: RulesQuery<'_>) -> impl Iterator<Item = ObjectId> + '_ {
    query
        .optional_location(ZoneKind::Command, None)
        .into_iter()
        .flat_map(move |location| query.objects_in(location))
        .copied()
        .filter(move |id| {
            query.object(*id).is_some_and(|object| {
                matches!(object.role, ObjectRole::ZoneCard) && plane(query.pack, object).is_some()
            })
        })
}

fn turn_face_up(query: RulesQuery<'_>, card: ObjectId) -> ZoneChangeRequest {
    ZoneChangeRequest::move_to(
        card,
        query.address().game,
        query.location(ZoneKind::Command, None),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    )
}

/// Whether the game is a Planechase game: it has a face-up plane or
/// phenomenon (rules 901.5 and 901.10).
pub(in crate::game) fn planechase(query: RulesQuery<'_>) -> bool {
    face_up_planes(query).next().is_some()
}

/// Rule 311.7: chaos ensues for the planar controller with a face-up card.
pub(in crate::game) fn chaos_can_ensue(query: RulesQuery<'_>, player: PlayerId) -> bool {
    planar_controller(query) == Some(player) && planechase(query)
}

/// Whether `player` can planeswalk (rule 701.31a).
pub(in crate::game) fn may_planeswalk(query: RulesQuery<'_>, player: PlayerId) -> bool {
    planar_controller(query) == Some(player) && planechase(query)
}

/// An instruction about the planes and the planar decks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::game) enum PlanarAct {
    Planeswalk,
    Chaos,
    /// Show the top card of the deck of the player to every player.
    RevealTop,
    /// Put the top card of that deck on its bottom.
    TopToBottom,
}

/// Performs `act` for `player`.
pub(in crate::game) fn planar_action(
    query: RulesQuery<'_>,
    player: PlayerId,
    act: PlanarAct,
    source: &ObjectReference,
    (mutations, requests): (&mut Vec<MagicEventKind>, &mut Vec<ZoneChangeRequest>),
    edits: &mut Vec<LibraryEdit>,
) -> Result<(), EngineFault> {
    let top = || {
        query
            .optional_location(ZoneKind::Command, Some(player))
            .and_then(|deck| query.objects_in(deck).last().copied())
    };
    match act {
        PlanarAct::Chaos => {
            if chaos_can_ensue(query, player) {
                mutations.push(MagicEventKind::KeywordActionPerformed {
                    game: query.address().game,
                    player,
                    action: PerformedKeywordAction::ChaosEnsues,
                    amount: 0,
                    object: None,
                    other: None,
                });
            }
        }
        PlanarAct::Planeswalk => requests.extend(planeswalk(query, player)?),
        // Rules 701.20a and 901.3: every player sees the card. A player
        // without a planar deck, or with an empty one, reveals nothing.
        PlanarAct::RevealTop => {
            if let Some(card) = top() {
                mutations.extend(super::knowledge::objects_mutations(
                    query,
                    &RulesSource::Object(source.clone()),
                    &query.active_game().player_ring,
                    &[card],
                )?);
            }
        }
        // The card stays in the deck, so a player who saw it still knows
        // it, as with a card that goes to the bottom of a library.
        PlanarAct::TopToBottom => {
            if let Some(card) = top() {
                edits.push(LibraryEdit::Reorder(LibraryReorder {
                    player,
                    objects: vec![card],
                    end: LibraryEnd::Bottom,
                    random: false,
                    deck: ReorderedDeck::Planar,
                }));
            }
        }
    }
    Ok(())
}

/// Rule 901.10: when the owner of the face-up plane leaves the game, the
/// planar controller turns the top card of their planar deck face up.
pub(in crate::game) fn replaces_departed_plane(
    query: RulesQuery<'_>,
    departed: impl Fn(PlayerId) -> bool,
) -> Option<ZoneChangeRequest> {
    face_up_planes(query).find(|id| query.owner(*id).is_some_and(&departed))?;
    let controller = planar_controller(query)?;
    let deck = query.optional_location(ZoneKind::Command, Some(controller))?;
    let top = query.objects_in(deck).last().copied()?;
    plane(query.pack, query.object(top)?)?;
    Some(turn_face_up(query, top))
}
