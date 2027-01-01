//! The printed bid opens a public, rotating choice. Its two outputs are
//! normal scalar registers for subsequent instructions in the same body.
use super::{ActionKind, Lowered, Lowering, Operation, Scope, ValueType, apply, engine_gap, ir};
use crate::oracle_node::bindings::Resolution;
use vizier_rules::{
    CaptureKind, CaptureSpec, MAXIMUM_BOUNDED_ITEMS, WINNING_BID_CAPTURE, WINNING_BIDDER_CAPTURE,
};

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::Bid {
        players: ir::PlayerSet::All,
        start,
    } = operation
    else {
        return Err(engine_gap(lowering, operation, "restricted bidders"));
    };
    if scope.resolution != Resolution::Spell
        || scope.winning_bid.is_some()
        || !scope.emitter.target_validation_only()
        || !matches!(start, None | Some(ir::Expr::Constant(0)))
    {
        return Err(engine_gap(
            lowering,
            operation,
            "bidding order or opening amount",
        ));
    }
    let controller = scope.controller();
    let fixed = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: fixed,
        value: start.is_some(),
    });
    apply(
        scope,
        ActionKind::ConductBidding,
        vec![controller, fixed],
        MAXIMUM_BOUNDED_ITEMS,
    );
    let mut result = |tag, value_type| {
        scope.emitter.capture(CaptureSpec {
            tag,
            kind: CaptureKind::ChosenValue,
            value_type,
        });
        let out = scope.emitter.register(value_type);
        scope.emitter.push(Operation::LoadCapture {
            out,
            capture_tag: tag,
        });
        out
    };
    scope.winning_bid = Some((
        result(WINNING_BIDDER_CAPTURE, ValueType::Player),
        result(WINNING_BID_CAPTURE, ValueType::Int),
    ));
    Ok(())
}
