//! The number of top library cards that one instruction reads. A number in the
//! card text is a constant. Any other number is read when the instruction is
//! applied (rule 608.2h).

use oracle_ir_grammar::model::ir;
use vizier_content_magic::bound_library_inspection::ComputedWindow;
use vizier_rules::{
    MAXIMUM_BOUNDED_ITEMS, Operation, QueryKind, Register, ValueType, choice_prefix::read_only,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::{objects, values};

#[derive(Clone, Copy)]
pub(super) enum TopCount<'a> {
    Fixed(u16),
    Computed(&'a ir::Expr),
}

impl TopCount<'_> {
    /// The bound of each set that the window fills.
    pub(super) fn bound(self) -> u16 {
        match self {
            Self::Fixed(count) => count,
            Self::Computed(_) => MAXIMUM_BOUNDED_ITEMS,
        }
    }
}

/// The player whose whole library a top segment reads (rule 401.1).
pub(super) fn owner(objects: &ir::ObjectSet) -> Result<&ir::PlayerRef, NodeCapability> {
    let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                players: ir::PlayerSet::One(player),
                zone: ir::EventZone::Library,
            },
        kind: ir::ObjectKind::Card,
        filter: ir::ObjectFilter::Any,
    } = objects
    else {
        return Err(NodeCapability::Slot("single unfiltered library"));
    };
    Ok(player)
}

/// Split a top segment into its owner and size.
pub(super) fn split<'a>(
    lowering: &mut Lowering,
    set: &'a ir::ObjectSet,
) -> Lowered<(&'a ir::PlayerRef, TopCount<'a>)> {
    if let ir::ObjectSet::Take {
        objects,
        count,
        from: ir::SequenceEnd::Top,
    } = set
        && !matches!(count, ir::Expr::Constant(_))
    {
        let player = owner(objects).map_err(|reason| lowering.refuse("ObjectSet", set, reason))?;
        return Ok((player, TopCount::Computed(count)));
    }
    let (player, count) = objects::library_prefix(lowering, set)?;
    Ok((player, TopCount::Fixed(count)))
}

/// Read the number and the size of `library`. The window has the smaller of
/// the two (rule 609.3), and a negative number reads nothing (rule 107.1b).
/// The bound of a set then limits the library, not the number.
pub(super) fn window(
    lowering: &mut Lowering,
    scope: &mut Scope,
    library: Register,
    expr: &ir::Expr,
) -> Lowered<ComputedWindow> {
    let first = scope.emitter.current_block().len();
    let requested = lowering.field("count", |lowering| {
        values::nonnegative(lowering, scope, expr)
    })?;
    let cards = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::Query {
        out: cards,
        kind: QueryKind::RegionObjectCount,
        inputs: vec![library],
    });
    let excess = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::CheckedSubtractFloorZero {
        out: excess,
        left: requested,
        right: cards,
    });
    // A waiting choice evaluates these operations again.
    if !scope.emitter.current_block()[first..].iter().all(read_only) {
        return Err(lowering.refuse("Expr", expr, NodeCapability::Slot("computed top count")));
    }
    Ok(ComputedWindow { requested, excess })
}
