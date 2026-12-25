//! Owner of `Operation::Conjure`, a digital instruction that puts new cards,
//! not tokens, into a zone. A conjure of a named card is one action, and so
//! is a duplicate of objects that are surely cards. A conjure that
//! shuffles its cards into the library puts them on top and then shuffles.
//!
//! Work: one or two actions; the engine creates at most the bounded number of
//! cards.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::super::bindings::{Resolution, Scope};
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::objects::Objects;
use super::super::operation::apply;
use super::super::{players, values, zone_groups};
use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, ConjureZone, MAXIMUM_BOUNDED_ITEMS, Register};

/// What the instruction conjures.
#[expect(
    clippy::large_enum_variant,
    reason = "one value lives while one instruction is lowered"
)]
enum Conjured<'a> {
    Named(&'a String),
    Duplicates(ir::ObjectSet),
    Each(&'a [String]),
}

/// Whether the object is surely a card: a token and a copy of a spell have no
/// card to duplicate.
fn card_object(lowering: &Lowering, scope: &Scope, object: &ir::ObjectRef) -> bool {
    if let ir::ObjectRef::Target { slot, .. } = object {
        scope.bindings.card_groups.contains(&slot.0)
    } else if matches!(object, ir::ObjectRef::EventSubject) {
        lowering.card_event || scope.subject_role.observes_spell()
    } else if let ir::ObjectRef::Result { result, .. } = object {
        scope.card_results.contains(&result.0)
    } else if let ir::ObjectRef::Query { objects, .. } = object {
        cards_only(lowering, scope, objects)
    } else {
        false
    }
}

/// Whether each object of the set is surely a card.
fn cards_only(lowering: &Lowering, scope: &Scope, objects: &ir::ObjectSet) -> bool {
    if let ir::ObjectSet::Targets(slot) = objects {
        scope.bindings.card_groups.contains(&slot.0)
    } else if let ir::ObjectSet::One(object) = objects {
        card_object(lowering, scope, object)
    } else if let ir::ObjectSet::Zone {
        scope: zones,
        kind,
        filter,
    } = objects
    {
        let held = if let ir::ZoneScope::Shared(zone) = zones {
            zone_groups::card_zone_only(zone)
        } else if let ir::ZoneScope::Players { zone, .. } = zones {
            zone_groups::card_zone_only(zone)
        } else {
            false
        };
        held || *kind == ir::ObjectKind::Card || zone_groups::admits_only_cards(filter)
    } else if matches!(objects, ir::ObjectSet::LibraryTops { .. }) {
        true
    } else if let ir::ObjectSet::Take { objects, .. } = objects {
        cards_only(lowering, scope, objects)
    } else if let ir::ObjectSet::Matching { objects, filter } = objects {
        zone_groups::admits_only_cards(filter) || cards_only(lowering, scope, objects)
    } else if let ir::ObjectSet::InZone { objects, zone } = objects {
        zone_groups::card_zone_only(zone) || cards_only(lowering, scope, objects)
    } else if let ir::ObjectSet::Union(parts) = objects {
        !parts.is_empty() && parts.iter().all(|part| cards_only(lowering, scope, part))
    } else if let ir::ObjectSet::Selected(result) | ir::ObjectSet::Recorded(result) = objects {
        scope.card_results.contains(&result.0)
    } else if let ir::ObjectSet::CostObjects {
        payment: ir::PaymentRef::Resolution(result),
        ..
    } = objects
    {
        scope.card_results.contains(&result.0)
    } else if let ir::ObjectSet::Transition { result, .. } = objects {
        scope.card_results.contains(&result.0)
    } else {
        false
    }
}

/// Remember the result of an instruction that names only cards: a sacrifice
/// or a move of cards, such as of permanents that are no tokens, and a
/// payment that only moves cards.
pub(in crate::oracle_node) fn note_result(
    lowering: &Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
) {
    let ir::Instruction::Effect { operation, result } = instruction else {
        return;
    };
    let cards = if let ir::Operation::Sacrifice { objects, .. }
    | ir::Operation::Move { objects, .. } = operation
    {
        cards_only(lowering, scope, objects)
    } else if let ir::Operation::PayCost { cost, .. } = operation {
        moves_only_cards(lowering, scope, cost)
    } else {
        false
    };
    if cards {
        scope.card_results.insert(result.0);
    }
}

/// Whether the cost is only moves of cards.
fn moves_only_cards(lowering: &Lowering, scope: &Scope, cost: &ir::Cost) -> bool {
    !cost.parts.is_empty()
        && cost.parts.iter().all(|part| {
            matches!(part, ir::CostPart::Move { selections, .. }
            if selections.iter().all(|selection| {
                cards_only(lowering, scope, &selection.objects)
            }))
        })
}

/// The zone of the new cards, and whether their library is then shuffled.
fn zone(destination: &ir::ConjureDestination) -> Result<(ConjureZone, bool), &'static str> {
    let (zone, shuffle, arrival) = match destination {
        ir::ConjureDestination::Hand(arrival) => (ConjureZone::Hand, false, arrival),
        ir::ConjureDestination::Graveyard(arrival) => (ConjureZone::Graveyard, false, arrival),
        ir::ConjureDestination::Library { position, arrival } => match position {
            ir::ConjurePosition::Top => (ConjureZone::LibraryTop, false, arrival),
            ir::ConjurePosition::Shuffled => (ConjureZone::LibraryTop, true, arrival),
            ir::ConjurePosition::Random
            | ir::ConjurePosition::AmongTop(..)
            | ir::ConjurePosition::FromTop(..) => {
                return Err("conjured card at an unknown or counted library position");
            }
        },
        ir::ConjureDestination::Battlefield(arrival) => {
            return battlefield(arrival).map(|zone| (zone, false));
        }
        ir::ConjureDestination::Exile { .. } => return Err("conjured card that is put into exile"),
        ir::ConjureDestination::Stack(..)
        | ir::ConjureDestination::Command(..)
        | ir::ConjureDestination::Ante(..)
        | ir::ConjureDestination::Outside(..)
        | ir::ConjureDestination::PlanarDeck(..) => return Err("conjure into this zone"),
    };
    if !arrival.counters.is_empty() || !arrival.states.is_empty() {
        return Err("conjured card that keeps counters or states outside the battlefield");
    }
    Ok((zone, shuffle))
}

/// How the new permanents enter.
fn battlefield(arrival: &ir::BattlefieldArrival) -> Result<ConjureZone, &'static str> {
    match &arrival.controller {
        None | Some(ir::EntryController::Owner) => {}
        Some(ir::EntryController::Player(_)) => {
            return Err("conjured permanent under the control of a named player");
        }
    }
    if !arrival.counters.is_empty() {
        return Err("conjured permanent that enters with counters from the instruction");
    }
    let attacking = match arrival.states.as_slice() {
        [] => false,
        [ir::BattlefieldState::Attacking { player: None, .. }] => true,
        _ => return Err("conjured permanent that enters with another state"),
    };
    Ok(match (arrival.tapped, attacking) {
        (false, false) => ConjureZone::Battlefield,
        (true, false) => ConjureZone::BattlefieldTapped,
        (false, true) => ConjureZone::BattlefieldAttacking,
        (true, true) => ConjureZone::BattlefieldTappedAttacking,
    })
}

pub(in crate::oracle_node) fn general(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::Conjure {
        actor,
        card,
        count,
        owner,
        destination,
    } = operation
    else {
        unreachable!("the caller selects Conjure");
    };
    let refuse = |lowering: &mut Lowering, gap| {
        lowering.refuse("Operation", operation, NodeCapability::Engine(gap))
    };
    let conjured = match card {
        ir::ConjuredCard::Named(name) if !name.is_empty() => Ok(Conjured::Named(name)),
        ir::ConjuredCard::Named(_) => Err("conjure of a card without a name"),
        ir::ConjuredCard::Duplicate(objects) if cards_only(lowering, scope, objects) => {
            Ok(Conjured::Duplicates(objects.clone()))
        }
        ir::ConjuredCard::DuplicateLastKnown(object) if card_object(lowering, scope, object) => {
            Ok(Conjured::Duplicates(ir::ObjectSet::One(object.clone())))
        }
        ir::ConjuredCard::Duplicate(..) | ir::ConjuredCard::DuplicateLastKnown(..) => {
            Err("conjure of a duplicate of an object that need not be a card")
        }
        ir::ConjuredCard::Spellbook { .. } | ir::ConjuredCard::SpellbookMatching { .. } => {
            Err("conjure from a spellbook, whose list no pinned source gives")
        }
        ir::ConjuredCard::Random(..) => Err("conjure of a random card of all printed cards"),
        ir::ConjuredCard::OneOf(..) => Err("conjure of one of several named cards"),
        ir::ConjuredCard::Each(names) => {
            if names.iter().any(String::is_empty) || names.is_empty() {
                Err("conjure of a card without a name")
            } else {
                Ok(Conjured::Each(names))
            }
        }
    };
    let conjured = conjured.map_err(|gap| refuse(lowering, gap))?;
    let (zone, shuffle) = zone(destination).map_err(|gap| refuse(lowering, gap))?;
    let ir::PlayerSet::One(actor) = actor else {
        return Err(refuse(lowering, "conjure by each of several players"));
    };
    let own = matches!(actor, ir::PlayerRef::AbilityController)
        && matches!(owner, None | Some(ir::PlayerRef::AbilityController));
    if owner.is_some() && !own {
        return Err(refuse(
            lowering,
            "conjured card of an owner other than the player who conjures",
        ));
    }
    if !matches!(
        scope.resolution,
        Resolution::Spell | Resolution::Activated | Resolution::Triggered
    ) && lowering.mode_conjured.is_none()
    {
        return Err(refuse(
            lowering,
            "conjure in a body that links no card definition",
        ));
    }
    let player = lowering.field("actor", |lowering| {
        players::lower_player(lowering, scope, actor)
    });
    let player = match conjured {
        Conjured::Named(name) => named(lowering, scope, operation, name, count, player?, zone)?,
        // The cards go to a zone without an order between them, so one
        // action for each name has the result of one.
        Conjured::Each(names) => {
            let player = player?;
            for name in names {
                named(lowering, scope, operation, name, count, player, zone)?;
            }
            player
        }
        Conjured::Duplicates(objects) => {
            if zone.entry().is_some() {
                return Err(refuse(
                    lowering,
                    "duplicate onto the battlefield of a card whose entry rules are unknown",
                ));
            }
            duplicates(lowering, scope, &objects, count, player?, zone)?
        }
    };
    if shuffle {
        apply(scope, ActionKind::ShuffleLibrary, vec![player], 1);
    }
    Ok(())
}

fn named(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    name: &String,
    count: &ir::Expr,
    player: Register,
    zone: ConjureZone,
) -> Lowered<Register> {
    let names = lowering
        .mode_conjured
        .as_mut()
        .unwrap_or(&mut scope.conjured);
    let which = names
        .iter()
        .position(|other| other == name)
        .unwrap_or_else(|| {
            names.push(name.clone());
            names.len() - 1
        });
    // Permanents of several names enter in one event (rule 608.2c), which
    // one action for each name does not give.
    let several = which > 0 && zone.entry().is_some();
    let Some(which) = u8::try_from(which).ok().filter(|_| !several) else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("permanents of several conjured definitions at once"),
        ));
    };
    let count = lowering.field("count", |lowering| {
        values::lower_int(lowering, scope, count)
    })?;
    let zone = scope.emitter.constant(zone.operand(which));
    apply(
        scope,
        ActionKind::ConjureCards,
        vec![player, count, zone],
        MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(player)
}

/// The cards of an earlier instruction that no reference finds: what it
/// sacrificed, as each last existed (rule 608.2h), and the card that it
/// moved into a hand or a library, where the duplicate is made of it (rule
/// 400.7j).
fn performed_cards(scope: &mut Scope, objects: &ir::ObjectSet) -> Option<Register> {
    if let ir::ObjectSet::Recorded(result) = objects
        && scope.unnamed.contains(&result.0)
    {
        return super::super::performed::departed(scope, result.0, None);
    }
    let ir::ObjectSet::One(ir::ObjectRef::Result {
        result,
        index: 0,
        phase: ir::ObjectPhase::After,
    }) = objects
    else {
        return None;
    };
    super::super::receipt::hidden_arrivals(
        scope,
        &ir::ObjectSet::Transition {
            result: result.clone(),
            phase: ir::ObjectPhase::After,
        },
    )
}

fn duplicates(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    count: &ir::Expr,
    player: Register,
    zone: ConjureZone,
) -> Lowered<Register> {
    let cards = lowering.field("card", |lowering| {
        if let Some(set) = performed_cards(scope, objects) {
            return Ok(Objects::Set(set, MAXIMUM_BOUNDED_ITEMS));
        }
        zone_groups::lower_objects(lowering, scope, objects)
    })?;
    let (objects, maximum) = cards.into_set(scope);
    let count = lowering.field("count", |lowering| {
        values::lower_int(lowering, scope, count)
    })?;
    let zone = scope.emitter.constant(zone.tag());
    apply(
        scope,
        ActionKind::ConjureDuplicate,
        vec![player, objects, count, zone],
        maximum,
    );
    Ok(player)
}
