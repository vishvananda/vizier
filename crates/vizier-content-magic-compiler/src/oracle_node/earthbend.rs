//! Each occurrence changes its own land. A single internal ability on
//! the owner returns that incarnation if it dies or is exiled.
use super::{
    bindings::Scope,
    context::{Lowered, Lowering, NodeCapability},
    frame::NodeBody,
    group::{self, NodePart, PartRole},
};
use crate::AbilityZone;
use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{ActionKind, Operation, Program, Register, ValueType};

pub(crate) fn earthbend_target(target: &ir::TargetSpec) -> bool {
    use ir::{ObjectFilter as Filter, PlayerRef::AbilityController, PlayerSet};
    matches!(&target.kind, ir::TargetKind::Object(domain) if domain.kind == ir::ObjectKind::Permanent && domain.zones == [ir::EventZone::Battlefield])
        && matches!(&target.filter, Filter::AllOf(filters)
            if matches!(filters.as_slice(),
                [Filter::CardType(CardType::Land), Filter::ControlledBy(PlayerSet::One(AbilityController))]
                | [Filter::ControlledBy(PlayerSet::One(AbilityController)), Filter::CardType(CardType::Land)]))
}

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    action: &ir::KeywordAction,
) -> Lowered<()> {
    let ir::KeywordAction::Earthbend {
        amount,
        object: ir::ObjectRef::Target { slot, index: 0 },
    } = action
    else {
        return Err(lowering.refuse(
            "KeywordAction",
            action,
            NodeCapability::Slot("target and earthbend amount"),
        ));
    };
    let Some(target) = scope
        .bindings
        .target(slot.0, 0)
        .filter(|binding| binding.permanent && scope.land_targets.contains(&slot.0))
    else {
        return Err(lowering.refuse(
            "KeywordAction",
            action,
            NodeCapability::Engine(
                "earthbend of a land that the announcement does not state as controlled",
            ),
        ));
    };
    if matches!(amount, ir::Expr::Constant(n) if u16::try_from(*n).is_err()) {
        return Err(lowering.refuse(
            "KeywordAction",
            action,
            NodeCapability::Slot("earthbend amount"),
        ));
    }
    // The return uses the original controller and the current ability's
    // owner, including when this action appears inside an announced mode.
    scope.controller();
    let owner = scope.ability();
    // The instruction reads the amount as it resolves; a negative value
    // counts as zero (rules 107.1b and 608.2h).
    let amount = lowering.field("amount", |lowering| {
        super::values::nonnegative(lowering, scope, amount)
    })?;
    let ordinal = *scope
        .land_return
        .get_or_insert_with(|| scope.emitter.register(ValueType::Int));
    super::operation::apply(
        scope,
        ActionKind::Earthbend,
        vec![target.register, amount, owner, ordinal],
        1,
    );
    scope.keyword_actions.insert("Earthbend");
    scope.keywords.push(crate::GrantedKeyword::Haste);
    Ok(())
}

// Assembly assigns ordinals after the printed lines have been bound.
// Fill the explicit register in the primary and each mode that uses it.
fn link(program: &mut Program, slot: Option<Register>, ordinal: u32) -> bool {
    let Some(out) = slot else { return false };
    program.operations.insert(
        0,
        Operation::ConstInt {
            out,
            value: i64::from(ordinal),
        },
    );
    true
}

pub(super) fn companion(body: &mut NodeBody, printed: usize) -> Option<Box<NodePart>> {
    let ordinal = super::attachment::companion_ordinal(printed);
    let mut required = link(&mut body.program, body.land_return.take(), ordinal);
    if let Some(modes) = &mut body.modes {
        for mode in &mut modes.modes {
            required |= link(&mut mode.program, mode.land_return.take(), ordinal);
        }
    }
    if !required {
        return None;
    }
    let ability = group::triggered(
        crate::compiler_earthbend::return_trigger(),
        vec![AbilityZone::Battlefield],
        crate::compiler_earthbend::return_program(),
    );
    // The return consumes the *new* object in the graveyard or exile.
    let ability = super::mechanic_trigger::with_captures(
        ability,
        &[crate::TriggerCapture::ZoneChangeSuccessor],
    );
    Some(Box::new(group::part(
        ability,
        PartRole::Named("internal.earthbend_return"),
    )))
}
