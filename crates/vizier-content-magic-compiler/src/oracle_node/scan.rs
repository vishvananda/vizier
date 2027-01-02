//! "Exile cards from the top of your library until you exile a nonland
//! card": one scan of one library. The scan names the cards from the top
//! through the last one that counts, and they move to exile as one batch.
//! The arrivals are the "cards exiled this way", and the arrivals that the
//! description holds are the cards that the text stops at.
//!
//! Work: one pass over the library for the description and one for the scan.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, ObjectPredicate, Operation, RegionKind, Register, SelectorKind, ValueType,
};

use super::bindings::{Extent, Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::move_results::{Moved, Producer};
use super::{library_top, movement, objects, players, values};
use crate::MAXIMUM_BOUNDED_ITEMS;

/// The matching arrivals of an earlier scan. `None` is another set, or a scan
/// that this program did not lower.
pub(super) fn matches(scope: &Scope, set: &ir::ObjectSet) -> Option<Register> {
    let ir::ObjectSet::ExileUntilMatches(result) = set else {
        return None;
    };
    scope.scan_matches.get(&result.0).copied()
}

/// "If the card's mana value is 4 or greater": a test of the cards that the
/// scan stops at, for a reader of their number or qualities.
pub(super) fn tested(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects_set: &ir::ObjectSet,
) -> Option<Lowered<Register>> {
    let ir::ObjectSet::Matching { objects, filter } = objects_set else {
        return None;
    };
    let held = matches(scope, objects)?;
    Some(
        lowering
            .field("filter", |lowering| {
                super::move_results::card_filter(lowering, scope, filter, None)
            })
            .and_then(|test| {
                objects::select_matching(lowering, scope, held, MAXIMUM_BOUNDED_ITEMS, test)
            }),
    )
}

/// "That card" of a scan that stops at one card: the set of that card, which
/// is empty when the library held none.
pub(super) fn one(scope: &Scope, set: &ir::ObjectSet) -> Option<Register> {
    let ir::ObjectSet::ExileUntilMatches(result) = set else {
        return None;
    };
    scope
        .scan_single
        .contains(&result.0)
        .then(|| matches(scope, set))?
}

/// The cards that the description of an earlier scan holds, named as a set
/// or as "that card". "That card" needs a scan that stops at one card. The
/// result is the scan and the set of those cards.
pub(super) fn named(scope: &Scope, set: &ir::ObjectSet) -> Option<(u32, Register)> {
    let (set, one) = if let ir::ObjectSet::One(ir::ObjectRef::Query { objects, index: 0 }) = set {
        (objects.as_ref(), true)
    } else {
        (set, false)
    };
    let ir::ObjectSet::ExileUntilMatches(result) = set else {
        return None;
    };
    if one && !scope.scan_single.contains(&result.0) {
        return None;
    }
    Some((result.0, matches(scope, set)?))
}

/// "The rest" of a scan, as a move takes it: the cards of the scan that are
/// still in exile. A card that left is a new object (rule 400.7). A count of
/// the scanned cards does not read this set.
///
/// "The rest" after "you may cast that card" leaves out the cards that the
/// scan stopped at: one that was not cast stays in exile.
pub(super) fn rest(scope: &mut Scope, set: &ir::ObjectSet) -> Option<Register> {
    if let ir::ObjectSet::Difference { objects, excluding } = set
        && let ir::ObjectSet::InZone {
            objects: scanned,
            zone: ir::EventZone::Exile,
        } = objects.as_ref()
        && let ir::ObjectSet::Transition { result, .. } = scanned.as_ref()
        && let ir::ObjectSet::ExileUntilMatches(stopped) = excluding.as_ref()
        && stopped.0 == result.0
    {
        let held = matches(scope, excluding)?;
        let arrived = rest(scope, scanned)?;
        let out = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.push(Operation::SelectMatching {
            out,
            objects: arrived,
            predicate: ObjectPredicate::Not(Box::new(ObjectPredicate::InSet { input: 0 })),
            inputs: vec![held],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
        return Some(out);
    }
    let ir::ObjectSet::Transition {
        result,
        phase: ir::ObjectPhase::After,
    } = set
    else {
        return None;
    };
    scope.scan_matches.get(&result.0)?;
    let (arrivals, exile) = scope.batch_moves.get(&result.0)?.receipt?;
    scope.emitter.require(Capability::CandidateSelection);
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::Select {
        out,
        selector: SelectorKind::ObjectsInSetInRegion,
        inputs: vec![arrivals, exile],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    Some(out)
}

pub(super) fn exile_until(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerRef,
    library: &ir::PlayerRef,
    stop: &ir::ExileLibraryStop,
) -> Lowered<()> {
    let visit = super::take::own_zone_of_a_visit(scope, library);
    // The actor differs from the owner only when it is the controller.
    if !matches!(actor, ir::PlayerRef::AbilityController) && !same_player(actor, library) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("scan of a library by a third player"),
        ));
    }
    if !order_committed(scope, visit) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("zone order after an earlier instruction of the program"),
        ));
    }
    let owner = lowering.field("library", |lowering| {
        players::lower_player(lowering, scope, library)
    })?;
    let region = movement::resolve_region(scope, RegionKind::Library, Some(owner));
    let scanned = lowering.field("stop", |lowering| match stop {
        ir::ExileLibraryStop::Matching { filter, count } => {
            let count = lowering.field("count", |lowering| {
                values::nonnegative(lowering, scope, count)
            })?;
            let test = lowering.field("filter", |lowering| {
                objects::graveyard_filter(lowering, scope, filter)
            })?;
            let held =
                objects::select_region(lowering, scope, objects::Region::Library(owner), test)?;
            Ok(through(
                scope,
                SelectorKind::TopObjectsThroughMatch,
                vec![region, held, count],
            ))
        }
        ir::ExileLibraryStop::CumulativeAtLeast {
            property: ir::Property::ManaValue,
            threshold,
        } => {
            let threshold = lowering.field("threshold", |lowering| {
                values::nonnegative(lowering, scope, threshold)
            })?;
            Ok(through(
                scope,
                SelectorKind::TopObjectsThroughManaValue,
                vec![region, threshold],
            ))
        }
        ir::ExileLibraryStop::CumulativeAtLeast { .. } => Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("scan until a total of this property"),
        )),
    })?;
    let exile = movement::resolve_region(scope, RegionKind::Exile, None);
    // The moves of all visits of a player loop are one event, which reports
    // no arrivals. A later instruction that reads them refuses.
    if visit {
        // A permission that follows the loop moves what its visits scanned.
        if super::play_offered_exile::gather(scope, scanned) {
            return Ok(());
        }
        let scanned = objects::Objects::Set(scanned, MAXIMUM_BOUNDED_ITEMS);
        return movement::move_batch(lowering, scope, scanned, exile, owner);
    }
    let Some((moves, arrivals)) = scope.emitter.move_arrivals(scanned, exile, owner, None) else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("library move sequence across steps"),
        ));
    };
    for operation in moves {
        scope.emitter.push(operation);
    }
    super::card_sets::left_by_top_move(scope);
    // No later instruction may take the program off the cursor.
    scope.counts_after_change = true;
    // A branch does not define the registers for the instructions after it.
    let Some(result) = scope
        .result
        .filter(|result| *result != u32::MAX && scope.emitter.depth() == 0)
    else {
        return Ok(());
    };
    scope.batch_moves.insert(
        result,
        Producer {
            moved: Moved::Exiled,
            receipt: Some((arrivals, exile)),
            one: false,
            own_mill: false,
            several_graveyards: false,
        },
    );
    if let ir::ExileLibraryStop::Matching { filter, count } = stop {
        if matches!(count, ir::Expr::Constant(1)) {
            scope.scan_single.insert(result);
        }
        let test = objects::graveyard_filter(lowering, scope, filter)?;
        let held =
            objects::select_matching(lowering, scope, arrivals, MAXIMUM_BOUNDED_ITEMS, test)?;
        scope.scan_matches.insert(result, held);
    }
    Ok(())
}

/// Whether a walk of a library here reads its committed order. A walk that
/// follows a move makes the resolution cursor commit each earlier
/// instruction. `visit` is a walk of the visited player's own library.
pub(super) fn order_committed(scope: &Scope, visit: bool) -> bool {
    if visit {
        return scope.extent == Extent::Whole || library_top::libraries_unchanged(scope);
    }
    !library_top::repeats(scope)
        && !scope.paying_cost
        && scope.mana_productions == 0
        && (scope.resolution != Resolution::Other || !scope.owns_program)
        && !scope
            .emitter
            .effects()
            .any(vizier_rules::choice_prefix::bypasses_cursor)
}

/// Whether the order of every library is known to a step of all players. No
/// effect so far moved a top card, or the cursor commits a batch of several
/// players before that step reads (rule 608.2c).
pub(super) fn orders_known(scope: &Scope) -> bool {
    library_top::tops_unmoved(scope)
        || order_committed(scope, false)
            && scope
                .emitter
                .effects()
                .any(|effect| matches!(effect, Operation::Simultaneous { .. }))
}

/// The two references name one player in the same words.
fn same_player(actor: &ir::PlayerRef, library: &ir::PlayerRef) -> bool {
    matches!(
        (serde_json::to_value(actor), serde_json::to_value(library)),
        (Ok(actor), Ok(library)) if actor == library
    )
}

fn through(scope: &mut Scope, selector: SelectorKind, inputs: Vec<Register>) -> Register {
    scope.emitter.require(Capability::CandidateSelection);
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::Select {
        out,
        selector,
        inputs,
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}
