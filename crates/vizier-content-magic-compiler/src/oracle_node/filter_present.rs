//! A comparison with the objects that are present, for a rule or a target
//! that holds no computed set. The engine finds the objects for each test.

use oracle_ir_grammar::model::ir;
use vizier_content_magic::RegionCardType;
use vizier_rules::{ObjectPredicate, PresentSet, SharedQuality, SharedWith};

use super::Inputs;
use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};

/// "Shares ... with" some permanent or the top card of a library.
pub(super) fn shared(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    (quality, with): (SharedQuality, SharedWith),
    others: &ir::ObjectSet,
) -> Lowered<ObjectPredicate> {
    if !matches!(with, SharedWith::AnyOf | SharedWith::AnotherOf) {
        return refuse(lowering, filter);
    }
    let (set, member) = if let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: member,
    } = others
    {
        (
            PresentSet::Battlefield,
            test(lowering, scope, inputs, member)?,
        )
    } else if matches!(others, ir::ObjectSet::LibraryTops(ir::PlayerSet::All)) {
        (PresentSet::LibraryTops, any_card())
    } else if let Some(player) = top_of_one_library(others) {
        // "That card": the top card of one library, which its owner has.
        let input = inputs.player(lowering, scope, player)?;
        (PresentSet::LibraryTops, ObjectPredicate::OwnedBy(input))
    } else {
        return refuse(lowering, filter);
    };
    Ok(ObjectPredicate::SharesWithPresent {
        quality,
        with,
        set,
        member: Box::new(member),
    })
}

/// "With the greatest mana value" among some permanents.
pub(super) fn extreme(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    (among, property, highest): (&ir::ObjectSet, &ir::Property, bool),
) -> Lowered<ObjectPredicate> {
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: member,
    } = among
    else {
        return refuse(lowering, filter);
    };
    let number = lowering.field("property", |lowering| {
        super::property_number(lowering, property)
    })?;
    let member = test(lowering, scope, inputs, member)?;
    Ok(ObjectPredicate::ExtremeAmongPresent {
        number,
        highest,
        member: Box::new(member),
    })
}

/// The test of each present object. No zone, arrival or card fact of the
/// candidate can come through it.
fn test(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    member: &ir::ObjectFilter,
) -> Lowered<ObjectPredicate> {
    let conjunctive = std::mem::replace(&mut inputs.conjunctive, false);
    let arrivals = std::mem::replace(&mut inputs.reads.arrivals, false);
    let card_subtypes = std::mem::replace(&mut inputs.reads.card_subtypes, false);
    let lowered = lowering.field("set", |lowering| {
        super::lower(lowering, scope, inputs, member)
    });
    inputs.conjunctive = conjunctive;
    inputs.reads.arrivals = arrivals;
    inputs.reads.card_subtypes = card_subtypes;
    Ok(lowered?.unwrap_or_else(any_card))
}

/// Every card has a card type (rule 205.2a).
fn any_card() -> ObjectPredicate {
    let types = RegionCardType::ALL
        .into_iter()
        .fold(0, |mask, kind| mask | kind.runtime_bit());
    ObjectPredicate::CardTypes(types)
}

fn top_of_one_library(others: &ir::ObjectSet) -> Option<&ir::PlayerRef> {
    let ir::ObjectSet::Take {
        objects,
        count: ir::Expr::Constant(1),
        from: ir::SequenceEnd::Top,
    } = others
    else {
        return None;
    };
    let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                zone: ir::EventZone::Library,
                players: ir::PlayerSet::One(player),
            },
        kind: ir::ObjectKind::Card,
        filter: ir::ObjectFilter::Any,
    } = objects.as_ref()
    else {
        return None;
    };
    Some(player)
}

fn refuse<T>(lowering: &mut Lowering, filter: &ir::ObjectFilter) -> Lowered<T> {
    Err(lowering.refuse(
        "ObjectFilter",
        filter,
        NodeCapability::Engine(super::shares::SET_AT_ANNOUNCEMENT),
    ))
}
