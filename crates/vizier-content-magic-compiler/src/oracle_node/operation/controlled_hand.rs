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
    fn selected_hand_inspection_and_offer_share_the_choice_register() {
        let text = "Target opponent chooses X cards from their hand. Look at those cards. You may cast a spell from among them without paying its mana cost.";
        let mut source = crate::oracle_node::tests::probe_source("Sorcery", text);
        source.mana_cost = Some("{X}{U}{B}".to_owned());
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, outcome) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            crate::oracle_node::CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = outcome.unwrap();
        let program = &card.abilities[0].program;
        assert!(vizier_rules::choice_prefix::staged_sequence(program));
        let actions: Vec<_> = program
            .operations
            .iter()
            .filter_map(|op| {
                if let Operation::ApplyAction { kind, inputs, .. } = op {
                    Some((*kind, inputs.as_slice()))
                } else {
                    None
                }
            })
            .collect();
        let [
            (ActionKind::ObjectSelection, [chooser, domain, count]),
            (ActionKind::InspectHand, [viewer, holder, inspected]),
            (ActionKind::OfferPlays, [caster, cards, ..]),
        ] = actions.as_slice()
        else {
            panic!("unexpected hand inspection program {program:?}")
        };
        assert_eq!(chooser, holder);
        assert_ne!(holder, viewer);
        assert_eq!(viewer, caster);
        assert_ne!(domain, inspected);
        assert_eq!(inspected, cards);
        assert_eq!(cards.value_type, ValueType::ObjectSet);
        assert_eq!(count.value_type, ValueType::Int);
        assert!(program.parameters.contains(count));
        assert!(program.operations.iter().any(|op| matches!(
            op, Operation::LoadCapture {
                out, capture_tag: vizier_rules::SELECTED_OBJECTS_CAPTURE
            } if out == cards
        )));
        assert!(
            !program
                .required_capabilities
                .contains(&Capability::RevealProposal)
        );
        let bytes =
            crate::artifact::encode_structured_fixture_artifact(vec![card], &rules).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert_eq!(rendered.plain_text(&pack.catalog).unwrap(), text);
    }

    #[test]
    fn selected_hand_look_rejects_missing_result_and_unseen_offer() {
        use crate::oracle_node::{body, play_cards};
        let target = serde_json::json!({"kind":"Target","args":{"slot":0,"index":0}});
        let selected = serde_json::json!({"kind":"Selected","args":7});
        let input = serde_json::json!({"instructions":[
            {"kind":"Effect","args":{"result":7,"operation":{"kind":"ChooseObjects","args":{
                "player":target,"objects":{"kind":"Zone","args":{
                    "scope":{"Players":{"zone":"Hand","players":{"kind":"One","args":target}}},
                    "kind":"Card","filter":{"kind":"Any"}
                }},"constraints":[],"count":{"AsManyAsCan":{"kind":"AnnouncedX"}}
            }}}},
            {"kind":"Effect","args":{"result":8,"operation":{"kind":"LookAt","args":{
                "player":{"kind":"AbilityController"},"objects":selected
            }}}}
        ]});
        let lower = |value| {
            let program: ir::Program = serde_json::from_value(value).unwrap();
            let mut scope = scope();
            scope.variable_x = true;
            body::lower_program(&mut Lowering::default(), &mut scope, &program).map(|()| scope)
        };
        let mut changed = input.clone();
        changed["instructions"][1]["args"]["operation"]["args"]["objects"]["args"] = 6.into();
        assert!(lower(changed).is_err());
        let mut missing = input.clone();
        missing["instructions"].as_array_mut().unwrap().pop();
        let offer = serde_json::json!({"kind":"PlayCards","args":{
            "action":"CastSpell","actor":{"kind":"One","args":{"kind":"AbilityController"}},
            "cards":selected,"count":{"UpTo":{"kind":"Constant","args":1}},"group":null,
            "terms":{"cast_filter":null,"condition":null,"cost":"Free","during":null,
                "effects":[],"face_down":null,"flash":false,"into_exile":false,
                "limit":null,"may_look":false,"spend_as":null,"then":null}
        }});
        let allows = |mut scope: Scope, value| {
            let operation = serde_json::from_value(value).unwrap();
            play_cards::lower(&mut Lowering::default(), &mut scope, &operation, false).is_ok()
        };
        assert!(!allows(lower(missing).unwrap(), offer.clone()));
        assert!(allows(lower(input.clone()).unwrap(), offer.clone()));
        let mut wrong = offer;
        wrong["args"]["actor"]["args"] = target;
        assert!(!allows(lower(input).unwrap(), wrong));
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
