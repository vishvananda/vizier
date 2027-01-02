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
use crate::gather::Gather as _;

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

/// The zone of "exiled this way": a filter of recorded arrivals that names
/// where the move put them, with the players of that zone and the rest of
/// the filter. A public zone only.
pub(super) struct ThisWay<'a> {
    pub(super) zone: RegionKind,
    pub(super) players: Option<&'a ir::PlayerSet>,
    pub(super) rest: Vec<&'a ir::ObjectFilter>,
}

pub(super) fn this_way(filter: &ir::ObjectFilter) -> Option<ThisWay<'_>> {
    let parts = if let ir::ObjectFilter::AllOf(parts) = filter {
        parts.iter().collect::<Vec<_>>()
    } else {
        vec![filter]
    };
    let mut found = None;
    let mut rest = Vec::new();
    for part in parts {
        if let ir::ObjectFilter::InZone(scope) = part {
            let (zone, players) = if let ir::ZoneScope::Shared(zone) = scope {
                (zone, None)
            } else if let ir::ZoneScope::Players { zone, players } = scope {
                (zone, Some(players))
            } else {
                return None;
            };
            let zone = match region_of(zone)? {
                zone @ (RegionKind::Graveyard | RegionKind::Exile) => zone,
                RegionKind::Battlefield
                | RegionKind::Hand
                | RegionKind::Library
                | RegionKind::Stack
                | RegionKind::Command
                | RegionKind::Ante => return None,
            };
            if found.replace((zone, players)).is_some() {
                return None;
            }
        } else {
            rest.push(part);
        }
    }
    let (zone, players) = found?;
    Some(ThisWay {
        zone,
        players,
        rest,
    })
}

/// The objects that a reader counts or tests as "exiled this way": those
/// that the move put there, as they last existed where they left, so a card
/// that left exile again still counts (rules 400.7 and 608.2h).
pub(super) fn sent(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Option<Lowered<Register>> {
    let ir::ObjectSet::Matching { objects, filter } = objects else {
        return None;
    };
    let Named {
        result,
        from: None,
        zone: None,
    } = named(objects)?
    else {
        return None;
    };
    let way = this_way(filter)?;
    // A noted mill or exile of cards has its own readers, with its zone.
    if way.players.is_some()
        || scope.outer_moves.contains(&result)
        || scope.batch_moves.contains_key(&result)
    {
        return None;
    }
    let departed = performed::sent(scope, result, way.zone)?;
    let [first, more @ ..] = way.rest.as_slice() else {
        return Some(Ok(departed));
    };
    let rest = if more.is_empty() {
        (*first).clone()
    } else {
        ir::ObjectFilter::AllOf(way.rest.iter().map(|part| (*part).clone()).gather())
    };
    Some(
        lowering
            .field("filter", |lowering| {
                filter::last_known(lowering, scope, &rest)
            })
            .and_then(|selected| {
                objects::select_matching(lowering, scope, departed, MAXIMUM_BOUNDED_ITEMS, selected)
            }),
    )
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
    // A type test on the result of an entry instruction reads just the
    // permanents that entered. A redirected move is not an entry, even
    // when its destination is public (rules 614.6 and 608.2h).
    if let ir::ObjectSet::Transition {
        result,
        phase: ir::ObjectPhase::After,
    } = source
        && let Some(predicate) = predicate
        && !scope.outer_moves.contains(&result.0)
        && let Some(entries) = performed::entries(scope, result.0)
    {
        return Some(
            matching(lowering, scope, entries, predicate, true).map(|set| match set {
                Objects::Set(set, _) => set,
                Objects::One(object) => object,
            }),
        );
    }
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

/// "The cards put into a graveyard this way", which names no instruction:
/// the arrivals in a graveyard of the one instruction of the program that can
/// move something before this one (rules 400.7 and 608.2c). `None` is another
/// set, or a program with no such instruction or several of them.
pub(super) fn put_into_graveyard(scope: &mut Scope, objects: &ir::ObjectSet) -> Option<Register> {
    if !matches!(
        objects,
        ir::ObjectSet::Earlier {
            what: ir::EarlierObjects::PutInGraveyard,
            by: None,
        }
    ) || scope.event_members.is_some()
        || !scope.batch_moves.is_empty()
    {
        return None;
    }
    let mut movers = scope.movers.iter();
    let arrived = match (movers.next().copied(), movers.next()) {
        (Some(result), None) if scope.unnumbered.is_empty() => arrivals(scope, result, None)?,
        (None, _) => performed::unnumbered_arrivals(scope)?,
        (Some(_), _) => return None,
    };
    Some(within(scope, arrived, RegionKind::Graveyard))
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
    let Named {
        result,
        from,
        mut zone,
    } = named(source)?;
    // An action finds only what is still in the zone, so "destroyed this way"
    // cards of a graveyard are the arrivals that are there now.
    let way = predicate.and_then(this_way).filter(|_| zone.is_none());
    let predicate = if let Some(way) = way {
        zone = Some(match way.zone {
            RegionKind::Exile => ir::EventZone::Exile,
            RegionKind::Graveyard
            | RegionKind::Battlefield
            | RegionKind::Hand
            | RegionKind::Library
            | RegionKind::Stack
            | RegionKind::Command
            | RegionKind::Ante => ir::EventZone::Graveyard,
        });
        let owned = way
            .players
            .map(|players| ir::ObjectFilter::OwnedBy(players.clone()));
        let mut rest = way
            .rest
            .iter()
            .map(|part| (*part).clone())
            .chain(owned)
            .gather::<Vec<_>>();
        match rest.len() {
            0 => None,
            1 => rest.pop(),
            2.. => Some(ir::ObjectFilter::AllOf(rest)),
        }
    } else {
        predicate.cloned()
    };
    let predicate = predicate.as_ref();
    let from = match from {
        None => None,
        // The record holds no stack origin; the move of the cast spell takes
        // nothing from another zone.
        Some(ir::EventZone::Stack) if scope.stack_movers.contains(&result) => None,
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

pub(super) fn matching(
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
pub(super) fn within(scope: &mut Scope, set: Register, zone: RegionKind) -> Register {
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
