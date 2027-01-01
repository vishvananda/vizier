//! Inspect a hand and cast a spell, or control its holder through a play.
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
    // Inspect before asking for a spell. The surrounding Optional, when
    // present, guards both operations. A hand can include uncastable cards.
    if matches!(then, ir::HandPick::CastFree)
        && matches!(actor, ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        && matches!(filter, ir::ObjectFilter::Any)
        && matches!(count, ir::Count::UpTo(ir::Expr::Constant(1)))
    {
        let caster = scope.controller();
        let holder = players::lower_player(lowering, scope, player)?;
        super::inspect_hand(scope, caster, holder, false);
        let cards = super::super::card_sets::hand_cards(scope, holder);
        super::super::play_cards::offer_free_cast(scope, caster, cards);
        return Ok(());
    }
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
            "actor, filter or count on a free cast from an inspected hand"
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
    fn inspected_hand_cast_requires_the_right_actor_filter_and_count() {
        let input = serde_json::json!({"kind":"PickFromHand","args":{
            "actor":{"kind":"One","args":{"kind":"AbilityController"}},
            "player":{"kind":"EventSubject"},
            "filter":{"kind":"Any"},"count":{"UpTo":{"kind":"Constant","args":1}},
            "then":"CastFree"
        }});
        let accepts = |value| {
            let operation = serde_json::from_value::<ir::Operation>(value).unwrap();
            let mut scope = Scope {
                resolution: super::super::super::bindings::Resolution::Triggered,
                event_player: super::super::super::bindings::EventPlayer::Available,
                ..Scope::default()
            };
            lower_operation(&mut Lowering::default(), &mut scope, &operation).is_ok()
        };
        assert!(accepts(input.clone()));
        for (field, replacement) in [
            (
                "actor",
                serde_json::json!({"kind":"One","args":{"kind":"EventSubject"}}),
            ),
            (
                "filter",
                serde_json::json!({"kind":"CardType","args":"Creature"}),
            ),
            (
                "count",
                serde_json::json!({"Exactly":{"kind":"Constant","args":1}}),
            ),
            (
                "count",
                serde_json::json!({"UpTo":{"kind":"Constant","args":2}}),
            ),
        ] {
            let mut changed = input.clone();
            changed["args"][field] = replacement;
            assert!(!accepts(changed));
        }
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
