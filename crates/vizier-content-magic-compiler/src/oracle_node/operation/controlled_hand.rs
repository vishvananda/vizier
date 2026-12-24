//! A player controls an opponent through the choice and ensuing play.
use super::{Extent, Lowered, Lowering, NodeCapability, Scope, ir, players};
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::PickFromHand {
        actor,
        player,
        filter,
        count,
        then,
    } = operation
    else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("control of another player while they play a chosen card"),
        ));
    };
    let target = players::lower_player(lowering, scope, player)?;
    if matches!(actor, ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        && matches!(filter, ir::ObjectFilter::Any)
        && matches!(count, ir::Count::Exactly(ir::Expr::Constant(1)))
        && matches!(then, ir::HandPick::TheyPlayIt)
        && scope.resolution == super::super::bindings::Resolution::Spell
        && scope.extent == Extent::Whole
        && scope.bindings.single_player_target()
        && scope.bindings.opponent_targets.contains(&target)
        && scope.emitter.controlled_hand_play(target)
    {
        Ok(())
    } else {
        let gap = if matches!(then, ir::HandPick::TheyPlayIt) {
            "control of another player while they play a chosen card"
        } else if matches!(then, ir::HandPick::TopOfLibrary) {
            "chosen library order for a moved set"
        } else if matches!(then, ir::HandPick::CastFree) {
            "cast of a card from another player's hand during a resolution"
        } else {
            "one discard of the cards that several choices from a hand take"
        };
        Err(lowering.refuse("Operation", operation, NodeCapability::Engine(gap)))
    }
}
#[cfg(test)]
mod controlled_hand_play_tests {
    use super::super::*;

    fn scope() -> Scope {
        let mut scope = Scope {
            resolution: super::super::super::bindings::Resolution::Spell,
            ..Scope::default()
        };
        let target = scope.emitter.target(ValueType::Player);
        scope.bindings.bind_target(0, 0, target, false);
        scope.bindings.opponent_targets.insert(target);
        scope.emitter.require(Capability::TargetValidation);
        scope.emitter.push(Operation::ValidateTarget {
            target,
            target_spec: 1,
        });
        scope.emitter.begin_body();
        scope
    }

    #[test]
    fn controlled_hand_play_rejects_changed_operands_and_context() {
        let input = serde_json::json!({"kind":"PickFromHand","args":{
            "actor":{"kind":"One","args":{"kind":"AbilityController"}},
            "player":{"kind":"Target","args":{"slot":0,"index":0}},
            "filter":{"kind":"Any"},"count":{"Exactly":{"kind":"Constant","args":1}},
            "then":"TheyPlayIt"
        }});
        let read = |value| serde_json::from_value::<ir::Operation>(value).unwrap();
        assert!(
            lower_operation(&mut Lowering::default(), &mut scope(), &read(input.clone())).is_ok()
        );
        let mut two = input.clone();
        two["args"]["count"]["Exactly"]["args"] = 2.into();
        assert!(lower_operation(&mut Lowering::default(), &mut scope(), &read(two)).is_err());
        let mut other_actor = input.clone();
        other_actor["args"]["actor"]["args"] =
            serde_json::json!({"kind":"Target","args":{"slot":0,"index":0}});
        assert!(
            lower_operation(&mut Lowering::default(), &mut scope(), &read(other_actor)).is_err()
        );
        let mut nested = scope();
        nested.extent = Extent::Step;
        assert!(
            lower_operation(&mut Lowering::default(), &mut nested, &read(input.clone())).is_err()
        );
        let mut non_opponent = scope();
        non_opponent.bindings.opponent_targets.clear();
        assert!(
            lower_operation(&mut Lowering::default(), &mut non_opponent, &read(input)).is_err()
        );
    }
}
