//! Owner of the cards that a card zone and a set of players name: graveyards,
//! hands, libraries and the shared exile zone (rules 400.1 and 404.1). The
//! group is one object set. Moves, counts and the shuffle into a library read
//! it. An effect that acts on a permanent does not.
//!
//! A battlefield set stays with `objects`. There a player's objects are the
//! objects that the player controls, and a card has no controller (rule
//! 108.4).
//!
//! Work: one selection visits each card of the named zones once, and one
//! predicate pass visits each selected card once. A move or a shuffle is one
//! more pass over the selected cards. Nothing selects inside a loop over cards.

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, IntegerComparison, IterationAuthority, MAXIMUM_BOUNDED_ITEMS,
    ObjectNumber, ObjectPredicate, ObjectStateFact, Operation, ProposalKind, QueryKind, RegionKind,
    Register, SelectorKind, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::objects::{Objects, Region};
use super::{filter, movement, objects, operation, players};
use crate::gather::Gather as _;

/// A zone that holds cards and not permanents or spells.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Zone {
    Graveyard,
    Hand,
    Library,
    Exile,
    Command,
}

/// The players whose cards a selection holds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Owners {
    One(Register),
    All,
    /// Some of the players. No single library holds their cards.
    Several,
}

struct Part {
    set: Register,
    owners: Owners,
}

/// Whose graveyard the cards of a target group are in (CR 404.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CardOwners {
    /// The controller's graveyard, so the controller owns every card.
    Controller,
    /// Any graveyard. Only a chosen card names a library.
    EachOwner,
    /// The graveyard of the target player of this slot, who owns every card.
    TargetPlayer(u16),
}

/// Record the graveyard that card targets name. A shuffle of a group needs
/// its libraries also when the group holds no card (CR 701.24d), and a
/// duplicate is made only of a card.
pub(super) fn note_group(scope: &mut Scope, target: &ir::TargetSpec) {
    if matches!(&target.kind, ir::TargetKind::Object(domain)
        if domain.kind == ir::ObjectKind::Ability)
    {
        scope.bindings.ability_slots.insert(target.slot.0);
    }
    if matches!(&target.kind, ir::TargetKind::Object(domain)
        if domain.kind == ir::ObjectKind::Any && domain.zones == [ir::EventZone::Stack])
    {
        scope.bindings.spell_or_ability_slots.insert(target.slot.0);
    }
    if card_target(target) {
        scope.bindings.card_groups.insert(target.slot.0);
    }
    if let Some(owners) = graveyard_owners(target) {
        scope
            .bindings
            .graveyard_groups
            .insert(target.slot.0, owners);
    }
}

/// "Cards from their graveyard", where the player is an earlier target: the
/// slot holds only cards of that player, also when it holds none.
pub(super) fn note_player_graveyard(scope: &mut Scope, target: &ir::TargetSpec) {
    let conjuncts = if let ir::ObjectFilter::AllOf(filters) = &target.filter {
        filters.as_slice()
    } else {
        std::slice::from_ref(&target.filter)
    };
    let player = conjuncts.iter().find_map(|filter| {
        if let ir::ObjectFilter::InZone(ir::ZoneScope::Players {
            zone: ir::EventZone::Graveyard,
            players: ir::PlayerSet::One(ir::PlayerRef::Target { slot, index: 0 }),
        }) = filter
        {
            Some(slot.0)
        } else {
            None
        }
    });
    // The rest of the slot already recorded a slot of graveyard cards.
    if let Some(player) = player
        && let Some(owners) = scope.bindings.graveyard_groups.get_mut(&target.slot.0)
    {
        *owners = CardOwners::TargetPlayer(player);
    }
}

/// Whether each object that the slot can target is a card: a token and a copy
/// of a spell are no cards.
fn card_target(target: &ir::TargetSpec) -> bool {
    let ir::TargetKind::Object(domain) = &target.kind else {
        return false;
    };
    domain.kind == ir::ObjectKind::Card
        || (!domain.zones.is_empty() && domain.zones.iter().all(card_zone_only))
        || admits_only_cards(&target.filter)
}

/// Whether the filter admits only cards.
pub(super) fn admits_only_cards(filter: &ir::ObjectFilter) -> bool {
    if let ir::ObjectFilter::AllOf(parts) = filter {
        parts.iter().any(admits_only_cards)
    } else if let ir::ObjectFilter::AnyOf(parts) = filter {
        !parts.is_empty() && parts.iter().all(admits_only_cards)
    } else if let ir::ObjectFilter::Not(inner) = filter {
        matches!(**inner, ir::ObjectFilter::Token)
    } else {
        matches!(filter, ir::ObjectFilter::IsCard)
    }
}

/// Only cards are objects of these zones (rules 111.7 and 704.5d).
pub(super) fn card_zone_only(zone: &ir::EventZone) -> bool {
    matches!(
        zone,
        ir::EventZone::Hand
            | ir::EventZone::Library
            | ir::EventZone::Graveyard
            | ir::EventZone::Exile
            | ir::EventZone::Command
    )
}

pub(super) fn graveyard_owners(target: &ir::TargetSpec) -> Option<CardOwners> {
    let ir::TargetKind::Object(domain) = &target.kind else {
        return None;
    };
    if domain.kind != ir::ObjectKind::Card
        || domain.zones != [ir::EventZone::Graveyard]
        || target.players.is_some()
    {
        return None;
    }
    if matches!(target.filter, ir::ObjectFilter::Any) {
        return Some(CardOwners::EachOwner);
    }
    let conjuncts = if let ir::ObjectFilter::AllOf(filters) = &target.filter {
        filters.as_slice()
    } else {
        std::slice::from_ref(&target.filter)
    };
    let zone = conjuncts.iter().find_map(|filter| {
        if let ir::ObjectFilter::InZone(zone) = filter {
            Some(zone)
        } else {
            None
        }
    })?;
    let (held, players) = card_zone(zone)?;
    if held != Zone::Graveyard {
        return None;
    }
    if matches!(
        players,
        Some(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
    ) {
        Some(CardOwners::Controller)
    } else if matches!(players, None | Some(ir::PlayerSet::All)) {
        Some(CardOwners::EachOwner)
    } else {
        None
    }
}

fn card_zone(zone: &ir::ZoneScope) -> Option<(Zone, Option<&ir::PlayerSet>)> {
    let (zone, players) = match zone {
        ir::ZoneScope::Shared(zone) => (zone, None),
        ir::ZoneScope::Players { zone, players } => (zone, Some(players)),
    };
    let zone = match zone {
        ir::EventZone::Graveyard => Zone::Graveyard,
        ir::EventZone::Hand => Zone::Hand,
        ir::EventZone::Library => Zone::Library,
        ir::EventZone::Exile => Zone::Exile,
        ir::EventZone::Command => Zone::Command,
        ir::EventZone::Battlefield
        | ir::EventZone::Stack
        | ir::EventZone::Ante
        | ir::EventZone::Outside
        | ir::EventZone::PlanarDeck => return None,
    };
    Some((zone, players))
}

/// The zone sets of an object set that names cards: one zone, or a union of
/// zones of which at least one holds cards.
fn parts(objects: &ir::ObjectSet) -> Option<&[ir::ObjectSet]> {
    let parts = if let ir::ObjectSet::Union(parts) = objects {
        parts.as_slice()
    } else {
        std::slice::from_ref(objects)
    };
    let cards = parts.iter().any(
        |part| matches!(part, ir::ObjectSet::Zone { scope, .. } if card_zone(scope).is_some()),
    );
    let zones = parts
        .iter()
        .all(|part| matches!(part, ir::ObjectSet::Zone { .. }));
    (cards && zones).then_some(parts)
}

/// "A creature card and a land card": the union of earlier choices, and of
/// graveyards beside a choice. Each choice keeps the identities that it
/// named, so the union moves or counts as one set (rule 608.2d).
fn chosen_parts(objects: &ir::ObjectSet) -> Option<&[ir::ObjectSet]> {
    let ir::ObjectSet::Union(parts) = objects else {
        return None;
    };
    let chosen = |part: &ir::ObjectSet| matches!(part, ir::ObjectSet::Selected(_));
    let graveyard = |part: &ir::ObjectSet| {
        matches!(part, ir::ObjectSet::Zone { scope, .. }
            if matches!(card_zone(scope), Some((Zone::Graveyard, _))))
    };
    (parts.iter().any(chosen) && parts.iter().all(|part| chosen(part) || graveyard(part)))
        .then_some(parts)
}

fn names_hidden_cards(parts: &[ir::ObjectSet]) -> bool {
    parts.iter().any(|part| {
        matches!(part, ir::ObjectSet::Zone { scope, .. }
            if matches!(card_zone(scope), Some((Zone::Hand | Zone::Library, _))))
    })
}

/// The objects of a move or a count, which can be cards outside the
/// battlefield.
pub(super) fn lower_objects(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Lowered<Objects> {
    // The cards of a shared zone are restricted to those that are there.
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(zone),
        ..
    } = objects
    else {
        return unrestricted(lowering, scope, objects);
    };
    let outer = scope.zone_restriction.replace(zone.clone());
    let lowered = unrestricted(lowering, scope, objects);
    scope.zone_restriction = outer;
    lowered
}

fn unrestricted(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Lowered<Objects> {
    // The winners of a vote are a recorded set, also when the vote named cards.
    if let Some(winners) = super::voting::winners(scope, objects) {
        return Ok(Objects::Set(winners, MAXIMUM_BOUNDED_ITEMS));
    }
    let Some(parts) = parts(objects)
        .or_else(|| chosen_parts(objects))
        // One record names its cards without a scan of exile.
        .filter(|_| !super::exile_record::names(objects))
    else {
        return objects::lower_objects(lowering, scope, objects);
    };
    let parts = select_parts(lowering, scope, objects, parts)?;
    let set = union(lowering, scope, objects, &parts)?;
    Ok(Objects::Set(set, MAXIMUM_BOUNDED_ITEMS))
}

/// A face-up exile of a card group. The exile region is resolved once for the
/// whole move (rule 608.2h). One player's cards move for that player.
pub(super) fn exile(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> Option<Lowered<()>> {
    let ir::MovementDestination::Exile {
        visibility: ir::ExileVisibility::FaceUp,
        arrival,
    } = destination
    else {
        return None;
    };
    if !arrival.counters.is_empty() || !arrival.states.is_empty() {
        return None;
    }
    let parts = parts(objects)?;
    Some(exile_parts(lowering, scope, objects, parts))
}

fn exile_parts(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    parts: &[ir::ObjectSet],
) -> Lowered<()> {
    // This move writes no linked-exile record. A card that left a hand or a
    // library can be one that "the exiled cards" names, so no other exile of
    // the face can supply that link (rule 607.2a).
    if names_hidden_cards(parts) {
        lowering.exile.record_move(false, false);
    }
    let (cards, player) = lowering.field("objects", |lowering| -> Lowered<_> {
        let parts = select_parts(lowering, scope, objects, parts)?;
        let owner = if let [
            Part {
                owners: Owners::One(owner),
                ..
            },
        ] = parts.as_slice()
        {
            Some(*owner)
        } else {
            None
        };
        let cards = union(lowering, scope, objects, &parts)?;
        Ok((cards, owner))
    })?;
    let player = player.unwrap_or_else(|| scope.controller());
    let region = movement::resolve_region(scope, RegionKind::Exile, None);
    movement::move_batch(
        lowering,
        scope,
        Objects::Set(cards, MAXIMUM_BOUNDED_ITEMS),
        region,
        player,
    )
}

/// "A card in exile that you own": a test of each member of a card zone is a
/// test of the zone's filter. The record of exiled cards reads its own.
fn matched_zone(objects: &ir::ObjectSet) -> Option<ir::ObjectSet> {
    let ir::ObjectSet::Matching {
        objects: members,
        filter: test,
    } = objects
    else {
        return None;
    };
    let ir::ObjectSet::Zone {
        scope,
        kind,
        filter,
    } = members.as_ref()
    else {
        return None;
    };
    card_zone(scope)?;
    if super::exile_record::names(objects) {
        return None;
    }
    let filter = if matches!(filter, ir::ObjectFilter::Any) {
        test.clone()
    } else {
        ir::ObjectFilter::AllOf(vec![filter.clone(), test.clone()])
    };
    Some(ir::ObjectSet::Zone {
        scope: scope.clone(),
        kind: kind.clone(),
        filter,
    })
}

/// The cards of a count. A hand or a library gives its size without a
/// selection. A count that must enumerate one is lowered only where an object
/// resolves and states a number, because a view recomputes each static value,
/// cost and condition without the hidden cards (rules 401.2 and 402.3).
pub(super) fn counted_objects(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Lowered<Objects> {
    if let Some(zone) = matched_zone(objects) {
        return counted_objects(lowering, scope, &zone);
    }
    let resolving = match scope.resolution {
        super::bindings::Resolution::Spell
        | super::bindings::Resolution::Activated
        | super::bindings::Resolution::Triggered => !scope.emitter.reads_only(),
        super::bindings::Resolution::Other => false,
    };
    if !resolving && parts(objects).is_some_and(names_hidden_cards) {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("count of the hidden cards that a filter describes"),
        ));
    }
    lower_objects(lowering, scope, objects)
}

fn select_parts(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    parts: &[ir::ObjectSet],
) -> Lowered<Vec<Part>> {
    if matches!(objects, ir::ObjectSet::Union(..)) {
        lowering.each("Union", parts, |lowering, part| {
            select_part(lowering, scope, part)
        })
    } else {
        Ok(vec![select_part(lowering, scope, objects)?])
    }
}

fn select_part(lowering: &mut Lowering, scope: &mut Scope, part: &ir::ObjectSet) -> Lowered<Part> {
    if let ir::ObjectSet::Zone {
        scope: zone,
        kind,
        filter,
    } = part
        && let Some((cards, players)) = card_zone(zone)
        && !super::exile_record::names(part)
    {
        return lowering.field("Zone", |lowering| {
            // Both operands record their refusals.
            let kind = if matches!(kind, ir::ObjectKind::Card | ir::ObjectKind::Any) {
                Ok(())
            } else {
                Err(lowering.field("kind", |lowering| {
                    lowering.refuse("ObjectKind", kind, NodeCapability::Slot("card"))
                }))
            };
            let selected = lowering.field("filter", |lowering| {
                card_filter(lowering, scope, cards, filter)
            });
            let region = lowering.field("scope", |lowering| {
                region(lowering, scope, zone, cards, players)
            });
            kind?;
            let mut selected = selected?;
            let (region, owners, owned_by) = region?;
            let mut terms = Vec::new();
            // A token in exile or command is not a card (rules 111.6 and 704.5d).
            if matches!(cards, Zone::Exile | Zone::Command) {
                terms.push(ObjectPredicate::Not(Box::new(ObjectPredicate::Token)));
            }
            if let Some((player, test)) = owned_by {
                let input = u16::try_from(selected.inputs.len()).map_err(|_| {
                    lowering.refuse("ObjectSet", part, NodeCapability::Slot("filter inputs"))
                })?;
                selected.inputs.push(filter::Input::Register(player));
                terms.push(match test {
                    OwnerTest::Is => ObjectPredicate::OwnedBy(input),
                    OwnerTest::Other => {
                        ObjectPredicate::Not(Box::new(ObjectPredicate::OwnedBy(input)))
                    }
                    OwnerTest::Opponent => ObjectPredicate::OwnedByOpponentOf(input),
                });
            }
            terms.extend(selected.predicate.take());
            selected.predicate = if terms.len() > 1 {
                Some(ObjectPredicate::All(terms))
            } else {
                terms.pop()
            };
            let set = objects::select_region(lowering, scope, region, selected)?;
            Ok(Part { set, owners })
        });
    }
    let Objects::Set(set, _) = objects::lower_objects(lowering, scope, part)? else {
        return Err(lowering.refuse(
            "ObjectSet",
            part,
            NodeCapability::Engine("union with a set of one object"),
        ));
    };
    Ok(Part {
        set,
        owners: Owners::Several,
    })
}

/// Whose cards a shared domain keeps, relative to one player.
#[derive(Clone, Copy)]
enum OwnerTest {
    Is,
    Other,
    Opponent,
}

/// The region to select from, the players it holds the cards of, and the
/// owner test that a shared domain still needs.
type Domain = (Region, Owners, Option<(Register, OwnerTest)>);

fn region(
    lowering: &mut Lowering,
    scope: &mut Scope,
    zone: &ir::ZoneScope,
    cards: Zone,
    players: Option<&ir::PlayerSet>,
) -> Lowered<Domain> {
    match players {
        None | Some(ir::PlayerSet::All) => {
            let region = every_player(lowering, zone, cards)?;
            Ok((region, Owners::All, None))
        }
        Some(ir::PlayerSet::OthersThan(player)) => {
            let region = every_player(lowering, zone, cards)?;
            let player = lowering.field("players", |lowering| {
                players::lower_player(lowering, scope, player)
            })?;
            Ok((region, Owners::Several, Some((player, OwnerTest::Other))))
        }
        // Every graveyard or the exile zone, less the cards of each player
        // who is no opponent (rules 102.2 and 102.3).
        Some(ir::PlayerSet::OpponentsOf(player)) => {
            let region = every_player(lowering, zone, cards)?;
            let player = lowering.field("players", |lowering| {
                players::lower_player(lowering, scope, player)
            })?;
            Ok((region, Owners::Several, Some((player, OwnerTest::Opponent))))
        }
        // The graveyards of several target players.
        Some(set @ ir::PlayerSet::Targets(..))
            if cards == Zone::Graveyard && super::targeted_players::is_group(scope, set) =>
        {
            let players = lowering.field("players", |lowering| {
                super::targeted_players::gather(lowering, scope, set)
            })?;
            Ok((Region::GraveyardsOf(players), Owners::Several, None))
        }
        Some(set @ (ir::PlayerSet::One(..) | ir::PlayerSet::Targets(..))) => {
            let owner = lowering.field("players", |lowering| {
                players::lower_single_player(lowering, scope, set)
            })?;
            let owned_by =
                matches!(cards, Zone::Exile | Zone::Command).then_some((owner, OwnerTest::Is));
            let region = match cards {
                Zone::Graveyard => Region::Graveyard(owner),
                Zone::Hand => Region::Hand(owner),
                Zone::Library => Region::Library(owner),
                Zone::Exile => Region::Exile,
                Zone::Command => Region::Command,
            };
            Ok((region, Owners::One(owner), owned_by))
        }
        // A card has an owner and no controller.
        Some(
            ir::PlayerSet::DamageRecipients
            | ir::PlayerSet::Intersection(..)
            | ir::PlayerSet::Matching { .. }
            | ir::PlayerSet::AtAnnouncement(..)
            | ir::PlayerSet::Union(..)
            | ir::PlayerSet::DamagedBy(..)
            | ir::PlayerSet::Scoped
            | ir::PlayerSet::OpponentsAttackedBy { .. }
            | ir::PlayerSet::GainedLifeBy(..)
            | ir::PlayerSet::PlaneAffiliation { .. }
            | ir::PlayerSet::SuggestedIn(..)
            | ir::PlayerSet::RelatedPlaneAffiliation { .. },
        ) => Err(lowering.refuse("ZoneScope", zone, NodeCapability::Slot("players' cards"))),
    }
}

fn every_player(lowering: &mut Lowering, zone: &ir::ZoneScope, cards: Zone) -> Lowered<Region> {
    match cards {
        Zone::Graveyard => Ok(Region::AllGraveyards),
        Zone::Exile => Ok(Region::Exile),
        Zone::Command => Ok(Region::Command),
        Zone::Hand => Ok(Region::AllHands),
        Zone::Library => Err(lowering.refuse(
            "ZoneScope",
            zone,
            NodeCapability::Engine("every player's hidden cards in one selection"),
        )),
    }
}

/// The parts name different zones or different owners' cards, and the
/// selector keeps one of each object.
fn union(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    parts: &[Part],
) -> Lowered<Register> {
    let mut sets = parts.iter().map(|part| part.set);
    let Some(mut all) = sets.next() else {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("union of no sets"),
        ));
    };
    for next in sets {
        let out = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.require(Capability::CandidateSelection);
        scope.emitter.push(Operation::Select {
            out,
            selector: SelectorKind::ObjectSetUnion,
            inputs: vec![all, next],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
        all = out;
    }
    Ok(all)
}

/// Only what describes the card itself. A controller, a tapped state or a
/// power that the card may not have is no test of a card in these zones.
fn card_atom(atom: &ObjectPredicate) -> bool {
    matches!(
        atom,
        ObjectPredicate::All(_)
            | ObjectPredicate::Any(_)
            | ObjectPredicate::Not(_)
            | ObjectPredicate::CardTypes(_)
            | ObjectPredicate::Supertype(_)
            | ObjectPredicate::Subtype(_)
            | ObjectPredicate::Colors(_)
            | ObjectPredicate::Colorless
            | ObjectPredicate::HasColorInput(_)
            | ObjectPredicate::HasCardTypeInput(_)
            | ObjectPredicate::HasCardNameInput(_)
            | ObjectPredicate::ChosenBySource { .. }
            | ObjectPredicate::CardName(_)
            | ObjectPredicate::CountsAsNamed(_)
            | ObjectPredicate::KeywordFamily(_)
            | ObjectPredicate::Shares { .. }
            | ObjectPredicate::InSet { .. }
            | ObjectPredicate::OwnedBy(_)
            | ObjectPredicate::OwnedByOpponentOf(_)
            | ObjectPredicate::SameObject(_)
            | ObjectPredicate::Compare {
                number: ObjectNumber::ManaValue | ObjectNumber::ColorCount,
                ..
            }
            | ObjectPredicate::CompareInput {
                number: ObjectNumber::ManaValue,
                ..
            }
            | ObjectPredicate::Keyword(_)
            | ObjectPredicate::HasCounter
            | ObjectPredicate::CounterCount { .. }
            | ObjectPredicate::State(
                // A card shows its Adventure in every zone (rule 715.2), a
                // commander stays one (rule 903.3), and an exiled card can be
                // face down, foretold or suspended (rules 406.3, 702.143c and
                // 702.62b).
                ObjectStateFact::HasAdventure
                    | ObjectStateFact::Commander
                    | ObjectStateFact::FaceDown
                    | ObjectStateFact::Foretold
                    | ObjectStateFact::Suspended
                    | ObjectStateFact::PutIntoGraveyardThisTurn
                    | ObjectStateFact::PutIntoGraveyardFromBattlefieldThisTurn
                    | ObjectStateFact::MilledThisTurn
                    | ObjectStateFact::DiscardedThisTurn
                    | ObjectStateFact::PutIntoGraveyardFromLibraryThisTurn
            )
    )
}

fn describes_a_card(predicate: &ObjectPredicate) -> bool {
    super::card_choice::holds_on_cards(predicate, false, card_atom)
}

/// The same description, of cards in exile.
pub(super) fn exiled_card_filter(
    lowering: &mut Lowering,
    scope: &mut Scope,
    filter: &ir::ObjectFilter,
) -> Lowered<filter::Filter> {
    card_filter(lowering, scope, Zone::Exile, filter)
}

fn card_filter(
    lowering: &mut Lowering,
    scope: &mut Scope,
    cards: Zone,
    filter: &ir::ObjectFilter,
) -> Lowered<filter::Filter> {
    let reads = filter::Reads {
        source: true,
        names: true,
        card_subtypes: true,
        computed: true,
        arrivals: cards == Zone::Graveyard,
        ..filter::Reads::default()
    };
    let lowered = filter::lower_reading(lowering, scope, reads, filter)?;
    if lowered
        .predicate
        .as_ref()
        .is_some_and(|predicate| !describes_a_card(predicate))
    {
        return Err(lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Engine("fact that a card outside the battlefield does not hold"),
        ));
    }
    Ok(lowered)
}

/// A group of cards that enters with counters and with other changes writes
/// those changes before its entry questions are answered, and the engine
/// faults on an effect for a card that has not entered. Refuse those groups.
pub(super) fn admit_move(
    lowering: &mut Lowering,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> Lowered<()> {
    let Some(parts) = parts(objects) else {
        return Ok(());
    };
    let arrival = match destination {
        ir::MovementDestination::Battlefield { arrival, .. } => arrival,
        ir::MovementDestination::Library { .. }
        | ir::MovementDestination::Exile { .. }
        | ir::MovementDestination::OwnersHand(..)
        | ir::MovementDestination::Hand { .. }
        | ir::MovementDestination::OwnersGraveyard(..)
        | ir::MovementDestination::CommandZone(..)
        | ir::MovementDestination::Ante(..)
        | ir::MovementDestination::OwnersPlanarDeck { .. } => return Ok(()),
    };
    if arrival.counters.is_empty() || arrival.states.is_empty() {
        return Ok(());
    }
    for part in parts {
        let ir::ObjectSet::Zone { scope, .. } = part else {
            continue;
        };
        if card_zone(scope).is_some() {
            return Err(lowering.refuse(
                "BattlefieldArrival",
                arrival,
                NodeCapability::Engine("entry questions of a countered group with other changes"),
            ));
        }
    }
    Ok(())
}

/// "This creature and ..." printed as one battlefield set: the source, each
/// single object that the set names, and each description by itself.
fn source_members(objects: &ir::ObjectSet) -> Option<Vec<ir::ObjectSet>> {
    let ir::ObjectSet::Zone {
        scope,
        kind,
        filter: ir::ObjectFilter::AnyOf(filters),
    } = objects
    else {
        return None;
    };
    let source = |filter: &ir::ObjectFilter| {
        matches!(filter, ir::ObjectFilter::SameObject(ir::ObjectRef::Source))
    };
    if !filters.iter().any(source) {
        return None;
    }
    Some(
        filters
            .iter()
            .map(|filter| {
                if let ir::ObjectFilter::SameObject(object) = filter {
                    ir::ObjectSet::One(object.clone())
                } else {
                    ir::ObjectSet::Zone {
                        scope: scope.clone(),
                        kind: kind.clone(),
                        filter: filter.clone(),
                    }
                }
            })
            .gather(),
    )
}

/// "Shuffle these cards into their owner's library" (rule 701.24). The cards
/// move as one batch, then the library is shuffled, also when there is no
/// card (rule 701.24d). The order of the cards in the move has no effect, so
/// the choice of rule 401.4 does not arise.
pub(super) fn shuffle_in(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> Option<Lowered<()>> {
    let ir::MovementDestination::Library {
        position: ir::LibraryPosition::Shuffled,
        order: ir::MovementOrder::DestinationDefault,
        arrival,
    } = destination
    else {
        return None;
    };
    if let ir::ObjectSet::Targets(slot) = objects
        && let Some(group) = scope.bindings.group(slot.0)
        && let Some(&owners) = scope.bindings.graveyard_groups.get(&slot.0)
        // One mandatory card stays with the single card move. A group that
        // can be empty still shuffles the controller's library (701.24d).
        && (group.maximum > 1
            || owners != CardOwners::EachOwner
                && scope.bindings.optional_groups.contains(&slot.0))
    {
        return Some((|| -> Lowered<()> {
            lowering.field("destination", |lowering| {
                movement::plain_card_arrival(lowering, arrival)
            })?;
            shuffle_group(lowering, scope, group.objects, group.maximum, owners)
        })());
    }
    // "Shuffle up to four cards from your graveyard into your library": the
    // chosen cards are the chooser's, who shuffles also with none (701.24d).
    if let ir::ObjectSet::Selected(result) = objects
        && scope.own_pile_choices.contains(&result.0)
        && let Some(&(cards, maximum)) = scope.selections.get(&result.0)
    {
        return Some((|| -> Lowered<()> {
            lowering.field("destination", |lowering| {
                movement::plain_card_arrival(lowering, arrival)
            })?;
            let controller = scope.controller();
            shuffle_chosen(lowering, scope, cards, maximum, controller)
        })());
    }
    if let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        ..
    } = objects
    {
        return Some((|| -> Lowered<()> {
            lowering.field("destination", |lowering| {
                movement::plain_card_arrival(lowering, arrival)
            })?;
            // A source that left the battlefield is in no zone set, but its
            // owner still shuffles (701.24c), so it is a member by itself.
            if let Some(members) = source_members(objects) {
                return super::moved_shuffle::lower(lowering, scope, objects, &members);
            }
            let moved = lowering.field("objects", |lowering| {
                objects::lower_objects(lowering, scope, objects)
            })?;
            let Objects::Set(moved, maximum) = moved else {
                return Err(lowering.refuse(
                    "ObjectSet",
                    objects,
                    NodeCapability::Engine("shuffle of a moved set"),
                ));
            };
            super::moved_shuffle::shuffle_in_owners(lowering, scope, moved, maximum)
        })());
    }
    let Some(parts) = parts(objects) else {
        let ir::ObjectSet::Union(members) = objects else {
            // "This creature and target creature" can also be one
            // battlefield set of both.
            let pair = super::shared_objects::source_and_target(scope, objects)?;
            return Some((|| -> Lowered<()> {
                lowering.field("destination", |lowering| {
                    movement::plain_card_arrival(lowering, arrival)
                })?;
                super::moved_shuffle::shuffle_in_owners(lowering, scope, pair, 2)
            })());
        };
        // "This creature and ...": the other forms keep their own path.
        let source =
            |member: &ir::ObjectSet| matches!(member, ir::ObjectSet::One(ir::ObjectRef::Source));
        if !members.iter().any(source) {
            return None;
        }
        return Some((|| -> Lowered<()> {
            lowering.field("destination", |lowering| {
                movement::plain_card_arrival(lowering, arrival)
            })?;
            super::moved_shuffle::lower(lowering, scope, objects, members)
        })());
    };
    Some((|| -> Lowered<()> {
        lowering.field("destination", |lowering| {
            movement::plain_card_arrival(lowering, arrival)
        })?;
        let held = parts.iter().all(|part| {
            matches!(part, ir::ObjectSet::Zone { scope, .. }
                if matches!(card_zone(scope), Some((Zone::Graveyard | Zone::Hand, _))))
        });
        if !held {
            return Err(lowering.refuse(
                "ObjectSet",
                objects,
                NodeCapability::Engine("shuffle of cards outside a graveyard or a hand"),
            ));
        }
        let selected = lowering.field("objects", |lowering| {
            select_parts(lowering, scope, objects, parts)
        })?;
        let owners = selected.first().map(|part| part.owners);
        let Some(owners @ (Owners::One(..) | Owners::All)) =
            owners.filter(|owners| selected.iter().all(|part| part.owners == *owners))
        else {
            return Err(lowering.refuse(
                "ObjectSet",
                objects,
                NodeCapability::Slot("shuffled libraries"),
            ));
        };
        let set = union(lowering, scope, objects, &selected)?;
        Objects::Set(set, MAXIMUM_BOUNDED_ITEMS).each(lowering, scope, |_, scope, card| {
            into_library(scope, card);
            Ok(())
        })?;
        shuffle(scope, owners);
        Ok(())
    })())
}

/// The legal cards of a target group go into their owners' libraries, and each
/// of those libraries is shuffled once. The controller of the controller's
/// graveyard shuffles also with no card (CR 701.24c, 701.24d). The owner of an
/// illegal target is not known, so that target names no library (CR 608.2b).
///
/// Work: one move for each card, then one pass over the cards for each player.
fn shuffle_group(
    lowering: &mut Lowering,
    scope: &mut Scope,
    cards: Register,
    maximum: u16,
    owners: CardOwners,
) -> Lowered<()> {
    Objects::Set(cards, maximum).each(lowering, scope, |_, scope, card| {
        into_library(scope, card);
        Ok(())
    })?;
    match owners {
        CardOwners::Controller => {
            let controller = scope.controller();
            shuffle(scope, Owners::One(controller));
        }
        CardOwners::EachOwner => shuffle_owners(scope, cards, maximum),
        // That player shuffles once, also with no card (701.24d). An
        // illegal player is skipped (608.2b).
        CardOwners::TargetPlayer(slot) => {
            let player = lowering.field("objects", |lowering| {
                players::lower_player(
                    lowering,
                    scope,
                    &ir::PlayerRef::Target {
                        slot: ir::TargetSlot(slot),
                        index: 0,
                    },
                )
            })?;
            shuffle(scope, Owners::One(player));
        }
    }
    Ok(())
}

/// Each player who owns one of the cards shuffles their library once.
fn shuffle_owners(scope: &mut Scope, cards: Register, maximum: u16) {
    each_owner(scope, cards, maximum, |scope, player| {
        operation::apply(scope, ActionKind::ShuffleLibrary, vec![player], 1);
    });
}

/// Visit each distinct owner once, in turn order (101.4, 607.3).
pub(super) fn each_owner(
    scope: &mut Scope,
    cards: Register,
    maximum: u16,
    emit: impl FnOnce(&mut Scope, Register),
) {
    let every = players::turn_order(scope);
    let item = scope.emitter.register(ValueType::Player);
    scope.emitter.open_block();
    let owned = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: owned,
        selector: SelectorKind::ObjectsInSetOwnedByPlayer,
        inputs: vec![cards, item],
        maximum,
    });
    let size = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::Query {
        out: size,
        kind: QueryKind::ObjectSetSize,
        inputs: vec![owned],
    });
    let one = scope.emitter.constant(1);
    let holds = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out: holds,
        comparison: IntegerComparison::GreaterThanOrEqual,
        left: size,
        right: one,
    });
    scope.emitter.open_block();
    emit(scope, item);
    let then_operations = scope.emitter.close_block();
    scope.emitter.push(Operation::If {
        condition: holds,
        then_operations,
        else_operations: Vec::new(),
    });
    let operations = scope.emitter.close_block();
    scope.emitter.push(Operation::ForEach {
        collection: every,
        item,
        maximum: MAXIMUM_BOUNDED_ITEMS,
        authority: IterationAuthority::FiniteCollection,
        operations,
    });
}

pub(super) fn into_library(scope: &mut Scope, card: Register) {
    let owner = players::query_player(scope, QueryKind::Owner, Capability::OwnerQuery, card);
    let library = movement::resolve_region(scope, RegionKind::Library, Some(owner));
    let controller = scope.controller();
    scope.emitter.require(Capability::ZoneMoveProposal);
    scope.emitter.mark_departure(card);
    scope.emitter.push(Operation::ProposeEvent {
        kind: ProposalKind::ZoneMove,
        inputs: vec![card, library, controller],
    });
}

/// Chosen cards of one player's hand go into that player's library, which is
/// then shuffled (CR 701.24). `maximum` bounds the cards.
pub(super) fn shuffle_chosen(
    lowering: &mut Lowering,
    scope: &mut Scope,
    cards: Register,
    maximum: u16,
    player: Register,
) -> Lowered<()> {
    Objects::Set(cards, maximum).each(lowering, scope, |_, scope, card| {
        into_library(scope, card);
        Ok(())
    })?;
    shuffle(scope, Owners::One(player));
    Ok(())
}

fn shuffle(scope: &mut Scope, owners: Owners) {
    if let Owners::One(player) = owners {
        operation::apply(scope, ActionKind::ShuffleLibrary, vec![player], 1);
        return;
    }
    let every = players::turn_order(scope);
    let item = scope.emitter.register(ValueType::Player);
    scope.emitter.open_block();
    operation::apply(scope, ActionKind::ShuffleLibrary, vec![item], 1);
    let operations = scope.emitter.close_block();
    scope.emitter.push(Operation::ForEach {
        collection: every,
        item,
        maximum: MAXIMUM_BOUNDED_ITEMS,
        authority: IterationAuthority::FiniteCollection,
        operations,
    });
}
