//! A resolving optional sacrifice whose chosen creatures must have enough
//! total power. The empty answer declines; all other answers pay together.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{
    ActionKind, Capability, IntegerComparison, MAXIMUM_BOUNDED_ITEMS, ObjectNumber,
    ObjectPredicate, Operation, QueryKind, SelectionSetTest, ValueType,
};

use super::super::bindings::{Extent, Resolution, Scope};
use super::super::context::{Lowered, Lowering};
use super::super::{choose_domain, filter, objects, operation};
use super::{Payment, branch, conditional};

/// Recognize only a complete optional payment and its source-sacrifice
/// consequence. Other payments retain their existing lowering or refusal.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    pair: &Payment<'_>,
) -> Option<Lowered<()>> {
    if scope.extent != Extent::Whole
        || scope.resolution != Resolution::Triggered
        || !scope.emitter.body_is_empty()
        || !pair.last
        || !pair.optional
        || !pair.negated
        || !matches!(pair.player, ir::PlayerRef::AbilityController)
        || !pair.otherwise.instructions.is_empty()
        || !matches!(
            pair.then.instructions.as_slice(),
            [ir::Instruction::Effect {
                operation: ir::Operation::Sacrifice {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                    choose: None,
                },
                ..
            }]
        )
    {
        return None;
    }
    let [ir::CostPart::Constrained { part, constraints }] = pair.cost.parts.as_slice() else {
        return None;
    };
    let ir::CostPart::Sacrifice {
        objects: printed,
        choose: Some(ir::Count::AnyNumber),
    } = part.as_ref()
    else {
        return None;
    };
    if !matches!(
        printed,
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: ir::ObjectFilter::CardType(CardType::Creature),
        }
    ) {
        return None;
    }
    let [
        ir::SelectionConstraint::TotalProperty {
            property: ir::Property::Power,
            comparison: ir::Comparison::GreaterOrEqual,
            amount: minimum @ ir::Expr::Constant(1..),
        },
    ] = constraints.as_slice()
    else {
        return None;
    };
    Some(emit(lowering, scope, pair, printed, minimum))
}

fn emit(
    lowering: &mut Lowering,
    scope: &mut Scope,
    pair: &Payment<'_>,
    printed: &ir::ObjectSet,
    minimum: &ir::Expr,
) -> Lowered<()> {
    let chooser = scope.controller();
    let (matching, maximum) = operation::sacrifice::sacrificed_set(lowering, scope, printed)?;
    let able = operation::sacrifice::sacrificeable(scope, matching);
    let controlled = filter::Filter {
        predicate: Some(ObjectPredicate::ControlledBy(0)),
        inputs: vec![filter::Input::Register(chooser)],
        zone: None,
    };
    let candidates = objects::select_matching(lowering, scope, able, maximum, controlled)?;
    let amount = choose_domain::amount(lowering, scope, &ir::Count::AnyNumber)?;
    let test = choose_domain::SetTest {
        kind: SelectionSetTest::EmptyOrTotalAtLeast(ObjectNumber::Power),
        bound: Some(minimum),
        groups: &[],
    };
    let chosen = choose_domain::select_tested(lowering, scope, chooser, candidates, amount, test)?;

    scope.emitter.require(Capability::StateQuery);
    let size = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::Query {
        out: size,
        kind: QueryKind::ObjectSetSize,
        inputs: vec![chosen],
    });
    let zero = scope.emitter.constant(0);
    let empty = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out: empty,
        left: size,
        right: zero,
        comparison: IntegerComparison::Equal,
    });
    // The source may have left or changed controllers before this resolves.
    // Lower the conditional sacrifice as a step, so it selects the source
    // among currently controlled permanents instead of requiring it for the
    // entire resolution program.
    let extent = std::mem::replace(&mut scope.extent, Extent::Step);
    let declined = branch(lowering, scope, "then", pair.then);
    scope.extent = extent;
    let declined = declined?;
    scope.emitter.open_block();
    operation::apply(
        scope,
        ActionKind::BatchSacrifice,
        vec![chosen],
        MAXIMUM_BOUNDED_ITEMS,
    );
    let sacrifice = scope.emitter.close_block();
    scope
        .emitter
        .push(conditional(empty, false, declined, sacrifice));
    Ok(())
}
