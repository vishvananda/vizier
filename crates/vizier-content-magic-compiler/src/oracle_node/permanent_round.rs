//! Bind the operands of the deployed sequential hand-to-battlefield procedure.
use super::{
    bindings::Scope,
    context::{Lowered, Lowering, NodeCapability},
};
use oracle_ir_grammar::model::ir;

#[derive(Clone, Copy, Debug)]
pub(super) enum State {
    Loop(u32),
    Optional(u32),
    Chosen { player: u32, result: u32 },
    Moved { result: u32 },
    Testing,
    Complete,
}

/// Each visit consumes one node and records only its typed operands. The
/// enclosing repeat emits the procedure only after every receipt was consumed.
pub(super) fn instruction(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
) -> Lowered<()> {
    if let ir::Instruction::ForEachPlayerInTurnOrder {
        players: ir::PlayerSet::All,
        binding,
        starting_with: Some(ir::PlayerRef::AbilityController),
        body,
    } = instruction
    {
        if scope.permanent_round.is_none() {
            scope.permanent_round = Some(State::Loop(binding.0));
            super::body::lower_sequence(lowering, scope, body)?;
            if matches!(scope.permanent_round, Some(State::Complete)) {
                return Ok(());
            }
        }
    } else if let ir::Instruction::Optional {
        decider: ir::PlayerRef::Bound(decider),
        body,
    } = instruction
    {
        if matches!(scope.permanent_round, Some(State::Loop(player)) if player == decider.0) {
            scope.permanent_round = Some(State::Optional(decider.0));
            super::body::lower_sequence(lowering, scope, body)?;
            if matches!(scope.permanent_round, Some(State::Complete)) {
                return Ok(());
            }
        }
    } else if let ir::Instruction::Effect { operation, result } = instruction {
        if let (
            Some(State::Optional(player)),
            ir::Operation::ChooseObjects {
                player: ir::PlayerRef::Bound(chooser),
                objects:
                    ir::ObjectSet::Zone {
                        scope:
                            ir::ZoneScope::Players {
                                zone: ir::EventZone::Hand,
                                players: ir::PlayerSet::One(ir::PlayerRef::Bound(owner)),
                            },
                        kind: ir::ObjectKind::Card,
                        filter: ir::ObjectFilter::AnyOf(types),
                    },
                count: ir::Count::AsManyAsCan(ir::Expr::Constant(1)),
                constraints,
            },
        ) = (scope.permanent_round, operation)
            && chooser.0 == player
            && owner.0 == player
            && constraints.is_empty()
            && super::scoped::permanent_card_union(types)
        {
            scope.permanent_round = Some(State::Chosen {
                player,
                result: result.0,
            });
            return Ok(());
        }
        if let (
            Some(State::Chosen {
                player,
                result: chosen,
            }),
            ir::Operation::Move {
                objects: ir::ObjectSet::Selected(selected),
                destination:
                    ir::MovementDestination::Battlefield {
                        controller: ir::EntryController::Player(ir::PlayerRef::Bound(controller)),
                        arrival,
                    },
                qualifiers,
            },
        ) = (scope.permanent_round, operation)
            && selected.0 == chosen
            && controller.0 == player
            && qualifiers.is_empty()
            && !arrival.tapped
            && arrival.controller.is_none()
            && arrival.counters.is_empty()
            && arrival.states.is_empty()
        {
            scope.permanent_round = Some(State::Moved { result: result.0 });
            return Ok(());
        }
        if matches!(
            (scope.permanent_round, operation),
            (Some(State::Testing), ir::Operation::RepeatProcess)
        ) {
            scope.permanent_round = Some(State::Complete);
            return Ok(());
        }
    } else if let ir::Instruction::If {
        condition,
        then,
        otherwise,
    } = instruction
        && let Some(State::Moved { result: moved }) = scope.permanent_round
        && otherwise.instructions.is_empty()
        && matches!(condition, ir::Condition::Compare { left: ir::Expr::CountObjects(receipt), test: ir::NumberTest::Compare { comparison: ir::Comparison::Greater, value: ir::Expr::Constant(0) } }
                if matches!(receipt.as_ref(), ir::ObjectSet::TransitionWhere { result, phase: ir::ObjectPhase::After, from: Some(ir::EventZone::Hand), to: Some(ir::EventZone::Battlefield) } if result.0 == moved))
    {
        scope.permanent_round = Some(State::Testing);
        super::body::lower_sequence(lowering, scope, then)?;
        if matches!(scope.permanent_round, Some(State::Complete)) {
            return Ok(());
        }
    }
    Err(lowering.refuse(
        "Instruction",
        instruction,
        NodeCapability::Engine("repeated permanent choice but the hand round"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle_node::CompilePath;
    use serde_json::json;
    use vizier_rules::{ActionKind, Operation, ResourceSequenceKind};

    fn round() -> serde_json::Value {
        serde_json::from_str(r#"{"instructions":[{"kind":"ForEachPlayerInTurnOrder","args":{
            "players":{"kind":"All"},"starting_with":{"kind":"AbilityController"},"binding":0,
            "body":{"instructions":[{"kind":"Optional","args":{"decider":{"kind":"Bound","args":0},"body":{"instructions":[
            {"args":{"operation":{"args":{"constraints":[],"count":{"AsManyAsCan":{"args":1,"kind":"Constant"}},"objects":{"args":{"filter":{"args":[{"args":"Artifact","kind":"CardType"},{"args":"Battle","kind":"CardType"},{"args":"Creature","kind":"CardType"},{"args":"Enchantment","kind":"CardType"},{"args":"Land","kind":"CardType"},{"args":"Planeswalker","kind":"CardType"}],"kind":"AnyOf"},"kind":"Card","scope":{"Players":{"players":{"args":{"args":0,"kind":"Bound"},"kind":"One"},"zone":"Hand"}}},"kind":"Zone"},"player":{"args":0,"kind":"Bound"}},"kind":"ChooseObjects"},"result":4},"kind":"Effect"},
            {"args":{"operation":{"args":{"destination":{"Battlefield":{"arrival":{"controller":null,"counters":[],"states":[],"tapped":false},"controller":{"Player":{"args":0,"kind":"Bound"}}}},"objects":{"args":4,"kind":"Selected"},"qualifiers":[]},"kind":"Move"},"result":5},"kind":"Effect"},
            {"args":{"condition":{"args":{"left":{"args":{"args":{"from":"Hand","phase":"After","result":5,"to":"Battlefield"},"kind":"TransitionWhere"},"kind":"CountObjects"},"test":{"args":{"comparison":"Greater","value":{"args":0,"kind":"Constant"}},"kind":"Compare"}},"kind":"Compare"},"otherwise":{"instructions":[]},"then":{"instructions":[{"args":{"operation":{"kind":"RepeatProcess"},"result":4294967295},"kind":"Effect"}]}},"kind":"If"}
            ]}}}]}
        }}]}"#).unwrap()
    }

    #[test]
    fn entry_round_requires_matching_player_and_receipts() {
        let lower = |value: serde_json::Value| {
            let program: ir::Program = serde_json::from_value(value).unwrap();
            let mut scope = Scope {
                resolution: super::super::bindings::Resolution::Spell,
                ..Scope::default()
            };
            super::super::coin::repeat(&mut Lowering::default(), &mut scope, &program)
                .map(|()| scope.emitter.finish(vizier_rules::ProgramKind::Resolution))
        };
        let value = round();
        let program = lower(value.clone()).unwrap();
        assert_eq!(
            program.all_players_resource_sequence(),
            Some(ResourceSequenceKind::EachPlayerMayPutPermanentFromHand)
        );
        for path in [
            "/instructions/0/args/body/instructions/0/args/decider/args",
            "/instructions/0/args/body/instructions/0/args/body/instructions/0/args/operation/args/objects/args/scope/Players/players/args/args",
            "/instructions/0/args/body/instructions/0/args/body/instructions/1/args/operation/args/destination/Battlefield/controller/Player/args",
            "/instructions/0/args/body/instructions/0/args/body/instructions/1/args/operation/args/objects/args",
            "/instructions/0/args/body/instructions/0/args/body/instructions/2/args/condition/args/left/args/args/result",
        ] {
            let mut changed = value.clone();
            *changed.pointer_mut(path).unwrap() = json!(99);
            assert!(lower(changed).is_err(), "{path}");
        }
    }

    #[test]
    fn eureka_compiles_to_repeated_entry_program() {
        let source: crate::CardSource = serde_json::from_value(json!({
            "oracle_id":"917f2b4b-79ec-4ded-b4c8-cbcf363cb23b", "name":"Eureka", "layout":"normal", "mana_cost":"{2}{G}{G}", "type_line":"Sorcery",
            "oracle_text":"Starting with you, each player may put a permanent card from their hand onto the battlefield. Repeat this process until no one puts a card onto the battlefield."
        })).unwrap();
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let program = &card.abilities[0].program;
        assert_eq!(
            program.all_players_resource_sequence(),
            Some(ResourceSequenceKind::EachPlayerMayPutPermanentFromHand)
        );
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::EachPlayerResourceSequence,
                continuation_slot: Some(0),
                ..
            }
        )));
        assert!(card.abilities[0].spec.targets.is_empty());
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        linked.verify(program).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}
