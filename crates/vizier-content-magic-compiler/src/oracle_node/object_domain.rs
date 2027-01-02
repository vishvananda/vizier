//! Owner of what an object set is to a reader that only reads it: a count, an
//! aggregate or a distinct count (rules 107.3 and 608.2h). Each set has one
//! domain. A reader states what it reads and which domains it can read after
//! an instruction; it does not decide by the shape of the set.
//!
//! A set of an earlier receipt is bound at the place of its instruction, so it
//! can be read later. Each other set is selected when the reading instruction
//! starts.
//!
//! Work: one selection visits each candidate of the named zones once, and one
//! pass visits each member once. A receipt read scans no zone.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{Operation, Register, ValueType};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::objects::{self, Objects};
use super::{receipt, zone_groups};

/// Where the members of a set come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Domain {
    /// Permanents that a description selects on the battlefield.
    Permanents,
    /// Cards that are in a graveyard or in exile.
    PublicCards,
    /// Cards that are in a hand or a library.
    HiddenCards,
    /// Spells or abilities on the stack.
    Stack,
    /// What the receipt of an earlier move, destruction, discard or payment
    /// holds. These objects are known from the time of that instruction.
    Receipt,
    /// Other objects that an instruction, an event or a link recorded.
    Recorded,
    /// Objects that a reference, a target or a choice names.
    Named,
    /// Objects of a zone that no other domain has, or of each zone.
    Elsewhere,
    /// A union of parts with different domains.
    Mixed,
}

/// What a reader does with the members.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reader {
    /// It takes their number.
    Count,
    /// It reads a number or a quality of each. One named object is a set of
    /// one for this reader, because the read fails for an object that is gone.
    Values,
}

fn zone_domain(scope: &ir::ZoneScope) -> Domain {
    let (ir::ZoneScope::Shared(zone) | ir::ZoneScope::Players { zone, .. }) = scope;
    match zone {
        ir::EventZone::Battlefield => Domain::Permanents,
        ir::EventZone::Graveyard | ir::EventZone::Exile => Domain::PublicCards,
        ir::EventZone::Hand | ir::EventZone::Library => Domain::HiddenCards,
        ir::EventZone::Stack => Domain::Stack,
        ir::EventZone::Command
        | ir::EventZone::Ante
        | ir::EventZone::Outside
        | ir::EventZone::PlanarDeck => Domain::Elsewhere,
    }
}

pub(super) fn domain(objects: &ir::ObjectSet) -> Domain {
    match objects {
        ir::ObjectSet::Zone { scope, .. } => zone_domain(scope),
        ir::ObjectSet::Matching { objects, .. }
        | ir::ObjectSet::Difference { objects, .. }
        | ir::ObjectSet::InZone { objects, .. }
        | ir::ObjectSet::Take { objects, .. } => domain(objects),
        ir::ObjectSet::Union(parts) => {
            let mut domains = parts.iter().map(domain);
            let first = domains.next().unwrap_or(Domain::Elsewhere);
            if domains.all(|next| next == first) {
                first
            } else {
                Domain::Mixed
            }
        }
        ir::ObjectSet::Transition { .. }
        | ir::ObjectSet::TransitionWhere { .. }
        | ir::ObjectSet::MovedBy { .. }
        | ir::ObjectSet::CostObjects { .. } => Domain::Receipt,
        ir::ObjectSet::Observed(_)
        | ir::ObjectSet::Damage(_)
        | ir::ObjectSet::Created(_)
        | ir::ObjectSet::Affected(_)
        | ir::ObjectSet::EventGroup
        | ir::ObjectSet::EventGroupDeparture
        | ir::ObjectSet::EventDepartureAuras
        | ir::ObjectSet::Unselected(_)
        | ir::ObjectSet::Unpaid(_)
        | ir::ObjectSet::Recorded(_)
        | ir::ObjectSet::Earlier { .. }
        | ir::ObjectSet::Copies(_)
        | ir::ObjectSet::OracleCopies(_)
        | ir::ObjectSet::ExileUntilMatches(_)
        | ir::ObjectSet::CounterRecipients(_)
        | ir::ObjectSet::FightParticipants(_)
        | ir::ObjectSet::FromHistory { .. }
        | ir::ObjectSet::FromHistoryDestinations { .. }
        | ir::ObjectSet::SacrificedAsEntered(_)
        | ir::ObjectSet::CreationLinkedCards(_)
        | ir::ObjectSet::PhysicalContacts { .. }
        | ir::ObjectSet::EntryPhysicalContacts => Domain::Recorded,
        ir::ObjectSet::One(_)
        | ir::ObjectSet::Targets(_)
        | ir::ObjectSet::TargetsFor { .. }
        | ir::ObjectSet::TargetsOf(_)
        | ir::ObjectSet::ChosenModeTargets
        | ir::ObjectSet::Selected(_)
        | ir::ObjectSet::Prepared(_)
        | ir::ObjectSet::SplicedOnto(_)
        | ir::ObjectSet::Blighted(_)
        | ir::ObjectSet::ClashWinningCard
        | ir::ObjectSet::OutsideGiftedCard
        | ir::ObjectSet::Scoped
        | ir::ObjectSet::Primitive { .. } => Domain::Named,
        ir::ObjectSet::DamageSources(_)
        | ir::ObjectSet::LibraryTops(_)
        | ir::ObjectSet::AnyZone(_)
        | ir::ObjectSet::OutsideTheGame(_) => Domain::Elsewhere,
    }
}

/// The players and the filter of a description of graveyard cards.
pub(super) fn graveyard(objects: &ir::ObjectSet) -> Option<(&ir::PlayerSet, &ir::ObjectFilter)> {
    if let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                players,
                zone: ir::EventZone::Graveyard,
            },
        kind: ir::ObjectKind::Card,
        filter,
    } = objects
    {
        Some((players, filter))
    } else {
        None
    }
}

/// The members of a set, for a reader that does not act on them.
pub(super) fn read(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    reader: Reader,
) -> Lowered<Register> {
    let counted = reader == Reader::Count;
    if let Some(members) = super::paid::members(lowering, scope, objects, counted) {
        return members;
    }
    if let Some(members) = receipt::members(lowering, scope, objects) {
        return members;
    }
    // The cards of several players take the owner test of the zone selector.
    if let Some((players, filter)) = graveyard(objects)
        && matches!(
            players,
            ir::PlayerSet::All | ir::PlayerSet::One(..) | ir::PlayerSet::Targets(..)
        )
    {
        return objects::graveyard_cards(lowering, scope, players, filter);
    }
    // "Each kind of counter on it" reads one object.
    if reader == Reader::Values && matches!(objects, ir::ObjectSet::One(_)) {
        return Ok(
            match zone_groups::counted_objects(lowering, scope, objects)? {
                Objects::Set(set, _) => set,
                Objects::One(object) => {
                    // A set holds objects, not the target value of one.
                    let object = super::object_refs::object_of(scope, object);
                    let set = scope.emitter.register(ValueType::ObjectSet);
                    scope.emitter.push(Operation::AsObjectSet {
                        out: set,
                        input: object,
                    });
                    set
                }
            },
        );
    }
    objects::counted_set(lowering, scope, objects)
}

/// Why a reader that has no lowering of this set refuses it: the fact that
/// no owner holds for it.
pub(super) fn gap(objects: &ir::ObjectSet) -> NodeCapability {
    use NodeCapability::{Binding, Engine};
    match objects {
        // No selection yields stack objects, and no receipt names what an
        // action did to each of them.
        ir::ObjectSet::Zone { scope, .. } if zone_domain(scope) == Domain::Stack => {
            Engine("action on each spell or ability on the stack")
        }
        ir::ObjectSet::One(_) | ir::ObjectSet::Zone { .. } | ir::ObjectSet::LibraryTops(_) => {
            Engine("this action on a set of objects")
        }
        ir::ObjectSet::Matching { objects, .. } => {
            part_gap(objects, Engine("this action on a filtered set"))
        }
        ir::ObjectSet::InZone { objects, .. } => {
            part_gap(objects, Engine("this action on a zone-filtered set"))
        }
        ir::ObjectSet::Difference { .. } => Engine("this action on a set difference"),
        ir::ObjectSet::Union(_) => Engine("this action on a union of sets"),
        ir::ObjectSet::Take { .. } => Engine("this action on the cards of a sequence"),
        ir::ObjectSet::Targets(_) => Engine("this action on a group of targets"),
        ir::ObjectSet::Observed(_) => Engine("looked-at cards that no register holds here"),
        ir::ObjectSet::Damage(_) => Engine("damage participants that no receipt holds"),
        ir::ObjectSet::Transition {
            phase: ir::ObjectPhase::Before,
            ..
        } => Engine("action on objects as they last existed"),
        ir::ObjectSet::Transition {
            phase: ir::ObjectPhase::After,
            ..
        }
        | ir::ObjectSet::TransitionWhere { .. } => {
            Engine("action on move arrivals that no receipt holds")
        }
        ir::ObjectSet::MovedBy { .. } => Engine("share of one player in this action"),
        ir::ObjectSet::CostObjects { payment, .. } => match payment {
            ir::PaymentRef::Resolution(_) => Engine("paid objects that the payment did not record"),
            // The stack object keeps these objects. The frame does not
            // supply this part of the cost.
            ir::PaymentRef::Activation
            | ir::PaymentRef::Casting { .. }
            | ir::PaymentRef::Branch => Engine("cost objects that the frame does not keep"),
        },
        ir::ObjectSet::Selected(_) | ir::ObjectSet::Recorded(_) => {
            Engine("a set that an earlier instruction chose or recorded, which no receipt holds")
        }
        ir::ObjectSet::Created(_) => Engine("no record of the created tokens of this instruction"),
        ir::ObjectSet::Affected(_) => Binding("continuous effect subjects"),
        // A trigger takes a captured set only for the programs that
        // `captured_object_set` (`triggers_evaluation.rs`) names.
        ir::ObjectSet::EventGroup | ir::ObjectSet::EventGroupDeparture => {
            Engine("objects of a grouped event")
        }
        ir::ObjectSet::Unselected(_) => Engine("unchosen objects of this choice"),
        ir::ObjectSet::Unpaid(_) => Engine("record of the objects that were not paid"),
        ir::ObjectSet::Earlier { .. } => Engine("earlier objects that nothing keeps"),
        ir::ObjectSet::Copies(_) | ir::ObjectSet::OracleCopies(_) => {
            Engine("copies of cards outside the offer that casts them")
        }
        ir::ObjectSet::Scoped => Engine("objects of the enclosing scope as a set"),
        ir::ObjectSet::Prepared(_) => Binding("prepared selection"),
        ir::ObjectSet::CreationLinkedCards(_) => Binding("linked exile"),
        ir::ObjectSet::FightParticipants(_) => Binding("fight participants"),
        ir::ObjectSet::TargetsFor { .. } => Binding("one participant's targets"),
        ir::ObjectSet::ExileUntilMatches(_) => {
            Engine("cards that a scan matched without an arrival record")
        }
        ir::ObjectSet::ChosenModeTargets => Binding("chosen mode targets"),
        ir::ObjectSet::EventDepartureAuras => {
            Engine("record of the Auras that left with an object")
        }
        ir::ObjectSet::CounterRecipients(_) => Binding("counter recipients"),
        ir::ObjectSet::Blighted(_) => Binding("blighted creature"),
        ir::ObjectSet::ClashWinningCard => Binding("clash card"),
        ir::ObjectSet::OutsideGiftedCard => Binding("gifted card"),
        ir::ObjectSet::DamageSources(_) => Engine("set of damage sources"),
        ir::ObjectSet::AnyZone(_) => Engine("cards in every zone"),
        ir::ObjectSet::OutsideTheGame(_) => Engine("cards outside the game"),
        ir::ObjectSet::Primitive { .. } => Engine("set without a definition"),
        ir::ObjectSet::SplicedOnto(_) => Engine("spliced cards"),
        ir::ObjectSet::TargetsOf(_) => Engine("targets of a stack object"),
        ir::ObjectSet::FromHistory { .. } | ir::ObjectSet::FromHistoryDestinations { .. } => {
            Engine("objects of past events")
        }
        ir::ObjectSet::SacrificedAsEntered(_) => Engine("record of the sacrificed permanents"),
        ir::ObjectSet::PhysicalContacts { .. } | ir::ObjectSet::EntryPhysicalContacts => {
            Engine("physical contact")
        }
    }
}

/// A part that no reader can select names the gap of the whole set. A part
/// that a description selects leaves the gap of the operation on it.
fn part_gap(part: &ir::ObjectSet, whole: NodeCapability) -> NodeCapability {
    if matches!(
        part,
        ir::ObjectSet::Zone { .. } | ir::ObjectSet::One(_) | ir::ObjectSet::Targets(_)
    ) {
        whole
    } else {
        gap(part)
    }
}
