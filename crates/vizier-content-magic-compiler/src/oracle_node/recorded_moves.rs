//! The objects that an instruction put into their new zones, for an
//! instruction that states no receipt of its own (rules 400.7 and 608.2c).
//! The engine records every zone change of the resolution as it is performed,
//! so a replaced or impossible move is not in the set. A card that left its
//! new zone again is a new object, which no later action finds.
//!
//! Work: one selection over the recorded objects for each read.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, MAXIMUM_BOUNDED_ITEMS, Operation, RegionKind, Register, SelectorKind, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering};
use super::objects::{self, Objects};
use super::{filter, flow, move_results, performed, receipt};

/// One set of the arrivals of an instruction.
struct Named {
    result: u32,
    /// The zone that the objects left, when the text names it.
    from: Option<ir::EventZone>,
    /// The zone that the objects are in, when the text names it.
    zone: Option<ir::EventZone>,
}

fn named(objects: &ir::ObjectSet) -> Option<Named> {
    if let ir::ObjectSet::Transition {
        result,
        phase: ir::ObjectPhase::After,
    } = objects
    {
        return Some(Named {
            result: result.0,
            from: None,
            zone: None,
        });
    }
    if let ir::ObjectSet::TransitionWhere {
        result,
        phase: ir::ObjectPhase::After,
        from,
        to: Some(zone),
    } = objects
    {
        return Some(Named {
            result: result.0,
            from: from.clone(),
            zone: Some(zone.clone()),
        });
    }
    if let ir::ObjectSet::InZone {
        objects: inner,
        zone,
    } = objects
        && let Some(mut named) = named(inner)
    {
        named.zone = Some(zone.clone());
        return Some(named);
    }
    None
}

/// The region of a zone that objects can be found in or leave.
fn region_of(zone: &ir::EventZone) -> Option<RegionKind> {
    match zone {
        ir::EventZone::Graveyard => Some(RegionKind::Graveyard),
        ir::EventZone::Exile => Some(RegionKind::Exile),
        ir::EventZone::Battlefield => Some(RegionKind::Battlefield),
        ir::EventZone::Hand => Some(RegionKind::Hand),
        ir::EventZone::Library => Some(RegionKind::Library),
        ir::EventZone::Stack
        | ir::EventZone::Command
        | ir::EventZone::Ante
        | ir::EventZone::Outside
        | ir::EventZone::PlanarDeck => None,
    }
}

/// The recorded arrivals of `result`. `None` when the program records none,
/// or the move took its objects where they cannot be found (rule 400.7j).
pub(super) fn arrivals(
    scope: &mut Scope,
    result: u32,
    from: Option<RegionKind>,
) -> Option<Register> {
    if scope.outer_moves.contains(&result) || receipt::moved_hidden(scope, result) {
        return None;
    }
    performed::arrived(scope, result, from)
}

/// The objects that an instruction took from a zone, as they last existed
/// there, for a reader of their number or qualities (rule 608.2h).
pub(super) fn departures(scope: &mut Scope, objects: &ir::ObjectSet) -> Option<Register> {
    let (result, from) = if let ir::ObjectSet::InZone {
        objects: inner,
        zone,
    } = objects
        && let ir::ObjectSet::Transition {
            result,
            phase: ir::ObjectPhase::Before,
        } = inner.as_ref()
    {
        (result.0, Some(zone))
    } else if let ir::ObjectSet::TransitionWhere {
        result,
        phase: ir::ObjectPhase::Before,
        from,
        to: None,
    } = objects
    {
        (result.0, from.as_ref())
    } else {
        return None;
    };
    let from = match from {
        None => None,
        Some(zone) => Some(region_of(zone)?),
    };
    performed::departed(scope, result, from)
}

/// The arrivals that a reader only counts or measures, where no action could
/// find them: a move that also put cards into a hand, and "cards put into
/// your graveyard this way" named by both of their zones (rule 608.2c).
pub(super) fn counted(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Option<Lowered<Register>> {
    let (source, predicate) = if let ir::ObjectSet::Matching { objects, filter } = objects {
        (objects.as_ref(), Some(filter))
    } else {
        (objects, None)
    };
    let (result, from, zone, both) = if let ir::ObjectSet::TransitionWhere {
        result,
        phase: ir::ObjectPhase::Before,
        from: Some(from),
        to: Some(zone),
    } = source
    {
        (result.0, Some(from.clone()), Some(zone.clone()), true)
    } else {
        let named = named(source)?;
        (named.result, named.from, named.zone, false)
    };
    if !scope.movers.contains(&result)
        || scope.outer_moves.contains(&result)
        || !both && !receipt::moved_hidden(scope, result)
    {
        return None;
    }
    let from = match from {
        None => None,
        Some(zone) => Some(region_of(&zone)?),
    };
    // Only a public zone has one region for the cards of every player.
    let region = match zone {
        None => None,
        Some(zone) => match region_of(&zone)? {
            region @ (RegionKind::Graveyard | RegionKind::Exile | RegionKind::Battlefield) => {
                Some(region)
            }
            RegionKind::Library
            | RegionKind::Hand
            | RegionKind::Stack
            | RegionKind::Command
            | RegionKind::Ante => return None,
        },
    };
    let arrived = performed::arrived(scope, result, from)?;
    let arrived = match region {
        None => arrived,
        Some(region) => within(scope, arrived, region),
    };
    let Some(predicate) = predicate else {
        return Some(Ok(arrived));
    };
    Some(
        matching(lowering, scope, arrived, predicate, false).map(|set| match set {
            Objects::Set(set, _) => set,
            Objects::One(object) => object,
        }),
    )
}

/// The objects that the instruction of `result` recorded, where no choice of
/// the program holds them: what a move put into its new zones, or what a tap
/// or an untap named (rule 608.2c).
pub(super) fn acted(
    lowering: &mut Lowering,
    scope: &mut Scope,
    result: u32,
) -> Option<Lowered<Objects>> {
    if let Some(set) = receipt::tapped_set(scope, result) {
        return Some(Ok(Objects::Set(set, MAXIMUM_BOUNDED_ITEMS)));
    }
    // "Each creature dealt damage this way" (rule 120.1).
    if let Some(set) = performed::damaged(scope, result) {
        return Some(Ok(Objects::Set(set, MAXIMUM_BOUNDED_ITEMS)));
    }
    if scope.unnamed.contains(&result)
        || !scope.movers.contains(&result) && !scope.batch_moves.contains_key(&result)
    {
        return None;
    }
    let arrivals = ir::ObjectSet::Transition {
        result: ir::ResultId(result),
        phase: ir::ObjectPhase::After,
    };
    Some(objects::move_arrivals(lowering, scope, &arrivals, result))
}

/// "If it's a Cave", asked of the object that an earlier move made: whether
/// one of the recorded arrivals passes the test (rules 400.7j and 608.2c).
/// A move that did not happen recorded none.
pub(super) fn arrival_test(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Option<Lowered<Register>> {
    let ir::Condition::ObjectMatches {
        object:
            ir::ObjectRef::Result {
                result,
                index: 0,
                phase: ir::ObjectPhase::After,
            },
        filter,
    } = condition
    else {
        return None;
    };
    if scope.unnamed.contains(&result.0) || !scope.movers.contains(&result.0) {
        return None;
    }
    let one_arrived = ir::Condition::Compare {
        left: ir::Expr::CountObjects(Box::new(ir::ObjectSet::Matching {
            objects: Box::new(ir::ObjectSet::Transition {
                result: result.clone(),
                phase: ir::ObjectPhase::After,
            }),
            filter: filter.clone(),
        })),
        test: ir::NumberTest::Compare {
            comparison: ir::Comparison::GreaterOrEqual,
            value: ir::Expr::Constant(1),
        },
    };
    Some(flow::lower_condition(lowering, scope, &one_arrived))
}

/// A set of recorded arrivals, with the zone and the filter of the text.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Option<Lowered<Objects>> {
    let (source, predicate) = if let ir::ObjectSet::Matching { objects, filter } = objects {
        (objects.as_ref(), Some(filter))
    } else {
        (objects, None)
    };
    let Named { result, from, zone } = named(source)?;
    let from = match from {
        None => None,
        Some(zone) => Some(region_of(&zone)?),
    };
    let region = match zone {
        None => None,
        Some(zone) => Some(region_of(&zone)?),
    };
    // No action finds a card in a hand or a library by itself.
    if matches!(region, Some(RegionKind::Hand | RegionKind::Library)) {
        return None;
    }
    let on_battlefield = region == Some(RegionKind::Battlefield)
        || receipt::entered_battlefield(scope, result)
        || performed::entered(scope, result, false);
    let arrived = arrivals(scope, result, from)?;
    let arrived = match region {
        None => arrived,
        Some(region) => within(scope, arrived, region),
    };
    let Some(predicate) = predicate else {
        return Some(Ok(Objects::Set(arrived, MAXIMUM_BOUNDED_ITEMS)));
    };
    Some(matching(
        lowering,
        scope,
        arrived,
        predicate,
        on_battlefield,
    ))
}

fn matching(
    lowering: &mut Lowering,
    scope: &mut Scope,
    set: Register,
    predicate: &ir::ObjectFilter,
    on_battlefield: bool,
) -> Lowered<Objects> {
    let selected = if on_battlefield {
        lowering.field("filter", |lowering| {
            filter::lower_filter(lowering, scope, predicate)
        })?
    } else {
        move_results::card_filter(lowering, scope, predicate, None)?
    };
    objects::select_matching(lowering, scope, set, MAXIMUM_BOUNDED_ITEMS, selected)
        .map(|set| Objects::Set(set, MAXIMUM_BOUNDED_ITEMS))
}

/// The members of a set that are in the zone.
fn within(scope: &mut Scope, set: Register, zone: RegionKind) -> Register {
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    if zone == RegionKind::Graveyard {
        scope.emitter.push(Operation::Select {
            out,
            selector: SelectorKind::ObjectsInSetInGraveyards,
            inputs: vec![set],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
    } else {
        let region = super::movement::resolve_region(scope, zone, None);
        scope.emitter.push(Operation::Select {
            out,
            selector: SelectorKind::ObjectsInSetInRegion,
            inputs: vec![set, region],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
    }
    out
}
