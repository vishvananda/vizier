//! Life gain and its revealed-card payment operand.
use super::{
    Lowered, Lowering, NodeCapability, Proposal, Scope, ir, propose_player_amount, values,
};
use vizier_rules::ValueType;
fn hand_symbol_gain(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    players: &ir::PlayerSet,
    amount: &ir::Expr,
) -> Lowered<()> {
    let fail = |lowering: &mut Lowering| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("revealed hand symbol consumer"),
        )
    };
    let Some(super::super::bindings::HandSymbols::Revealed(result)) = scope.hand_symbols else {
        return Err(fail(lowering));
    };
    if !scope.final_step || !super::super::players::is_controller(players) {
        return Err(fail(lowering));
    }
    let Some((selected, color, factor)) = values::selected_mana_symbols(amount) else {
        return Err(fail(lowering));
    };
    if selected != result {
        return Err(fail(lowering));
    }
    scope.controller();
    scope.emitter.parameter(ValueType::ObjectSet);
    if !scope
        .emitter
        .emit_sole_program(vizier_content_magic::chroma_reveal::program(color, factor))
    {
        return Err(fail(lowering));
    }
    scope.object_choice = Some(crate::ResolutionObjectChoiceSpec {
        predicate: crate::TargetSpecPredicate::ZoneCards {
            zone: crate::AbilityZone::Hand,
            card_types: vec![],
            required_supertypes: vec![],
            required_subtypes: vec![],
        },
        source_player: crate::TriggerPlayer::AbilityController,
        chooser: crate::TriggerPlayer::AbilityController,
        minimum: 0,
        maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        reveal: true,
    });
    scope.hand_symbols = None;
    Ok(())
}

pub(super) fn gain_life(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    players: &ir::PlayerSet,
    amount: &ir::Expr,
) -> Lowered<()> {
    if scope.hand_symbols.is_some() {
        return hand_symbol_gain(lowering, scope, operation, players, amount);
    }
    propose_player_amount(lowering, scope, players, amount, Proposal::GainLife)
}
