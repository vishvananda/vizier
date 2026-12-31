//! Fateseal chooses the opponent on resolution, independently of any targets.
use super::super::{chosen, movement};
use super::{
    Lowered, Lowering, MAXIMUM_BOUNDED_ITEMS, NodeCapability, Scope, apply, controller_acts, ir,
};
use vizier_rules::{ActionKind, RegionKind};

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
    amount: &ir::Expr,
) -> Lowered<()> {
    controller_acts(lowering, operation, actor)?;
    if !chosen::can_ask(lowering, scope) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("a choice of opponent outside stack resolution"),
        ));
    }
    let ir::Expr::Constant(value) = amount else {
        return Err(lowering.refuse(
            "Expr",
            amount,
            NodeCapability::Slot("computed fateseal count"),
        ));
    };
    let Some(bound) = u16::try_from(*value)
        .ok()
        .filter(|n| (1..=MAXIMUM_BOUNDED_ITEMS).contains(n))
    else {
        return Err(lowering.refuse("Expr", amount, NodeCapability::Slot("fateseal count")));
    };
    let viewer = scope.controller();
    let owner = chosen::fresh_opponent(scope);
    let library = movement::resolve_region(scope, RegionKind::Library, Some(owner));
    let count = scope.emitter.constant(*value);
    apply(
        scope,
        ActionKind::InspectLibraryTop,
        vec![viewer, owner, count],
        bound,
    );
    apply(
        scope,
        ActionKind::ReorderRegionTop,
        vec![viewer, library, count, library],
        bound,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CardSource, OracleGrammarCompiler, default_ruleset};
    use vizier_rules::{DecisionKind, Operation, SelectorKind};

    #[test]
    fn the_chosen_opponent_supplies_both_ends_of_the_inspected_window() {
        let source: CardSource = serde_json::from_value(serde_json::json!({
            "name":"Window Probe", "oracle_id":"00000000-0000-4000-8000-00000000fa81",
            "layout":"normal", "type_line":"Instant", "mana_cost":"{4}{U}",
            "oracle_text":"Put target creature on top of its owner's library, then fateseal 2.",
            "keywords":["Fateseal"]
        }))
        .unwrap();
        let compiler = OracleGrammarCompiler::shared().unwrap();
        let card = compiler
            .compile(&source, &default_ruleset().unwrap())
            .unwrap();
        let program = &card.abilities[0].program;
        assert!(vizier_rules::choice_prefix::staged_sequence(program));
        let mut operations = program.operations.iter();
        let options = operations
            .find_map(|op| {
                if let Operation::Select {
                    selector: SelectorKind::OpponentChoiceOptions,
                    out,
                    ..
                } = op
                {
                    Some(*out)
                } else {
                    None
                }
            })
            .unwrap();
        let Some(Operation::Choose {
            out: owner,
            player: actor,
            kind: DecisionKind::Player,
            options: offered,
            ..
        }) = operations.next()
        else {
            panic!("opponent is chosen on resolution");
        };
        assert_eq!(options, *offered);
        assert_ne!(actor, owner);
        let Some(Operation::ResolveRegion {
            out: library,
            kind: RegionKind::Library,
            owner: Some(player),
        }) = operations.next()
        else {
            panic!("chosen library");
        };
        assert_eq!(player, owner);
        let Some(Operation::ConstInt { out: n, value: 2 }) = operations.next() else {
            panic!("window size");
        };
        assert!(matches!(operations.next(), Some(Operation::ApplyAction {
            kind: ActionKind::InspectLibraryTop, inputs, item_bound: 2, ..
        }) if inputs.as_slice() == [*actor, *owner, *n]));
        assert!(matches!(operations.next(), Some(Operation::ApplyAction {
            kind: ActionKind::ReorderRegionTop, inputs, item_bound: 2, ..
        }) if inputs.as_slice() == [*actor, *library, *n, *library]));
    }
}
