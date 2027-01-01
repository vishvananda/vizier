//! Typed observations consumed by the deployed public name-choice continuation.
use oracle_ir_grammar::model::ir;
use vizier_rules::Register;

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};

#[derive(Debug)]
pub(super) struct Binding {
    player: Register,
    identity: (u16, u16),
    revealed: Option<u32>,
}

#[derive(Debug, PartialEq, Eq)]
enum Predicate {
    Exists(u32),
    Named(u32),
}

#[derive(Debug, PartialEq, Eq)]
enum Fact {
    Branch {
        test: Predicate,
        yes: Vec<Fact>,
        no: Vec<Fact>,
    },
    Move {
        result: u32,
        hand: bool,
    },
    Damage {
        player: (u16, u16),
        amount: i64,
    },
}

fn player(player: &ir::PlayerRef) -> Option<(u16, u16)> {
    if let ir::PlayerRef::Target { slot, index } = player {
        Some((slot.0, *index))
    } else {
        None
    }
}

/// Read the choice alone; the reveal, tests and branch operations bind later.
pub(super) fn start(scope: &mut Scope, operation: &ir::Operation) -> bool {
    let ir::Operation::ChooseValue {
        choosers: ir::PlayerSet::One(chooser),
        kind: ir::ValueKind::CardName,
        terms,
    } = operation
    else {
        return false;
    };
    let Some(identity) = player(chooser) else {
        return false;
    };
    let Some(target) = scope.bindings.sole_target(identity.0) else {
        return false;
    };
    if scope.resolution != Resolution::Activated
        || !scope.whole_step
        || scope.final_step
        || !scope.bindings.single_player_target()
        || identity.1 != 0
        || !scope.emitter.validated_target_prefix(target.register)
        || !super::chosen::exactly(terms, 1)
        || terms.ordered
        || terms.random
        || terms.secret
        || terms.unchosen
        || !terms.except.is_empty()
        || !matches!(terms.options.as_slice(), [ir::Operand::Term { family, form, operands }] if family == "CardsInOracle" && form == "AnyOracleCard" && operands.is_empty())
    {
        return false;
    }
    scope.named_top = Some(Binding {
        player: target.register,
        identity,
        revealed: None,
    });
    true
}

/// The reveal independently records the actual library owner and result ID.
pub(super) fn operation(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let invalid = |l: &mut Lowering| {
        l.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("named top-card reveal"),
        )
    };
    let binding = scope.named_top.as_mut().ok_or_else(|| invalid(lowering))?;
    let ir::Operation::Reveal {
        objects:
            ir::ObjectSet::Take {
                objects,
                count: ir::Expr::Constant(1),
                from: ir::SequenceEnd::Top,
            },
    } = operation
    else {
        return Err(invalid(lowering));
    };
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Card,
        scope:
            ir::ZoneScope::Players {
                players: ir::PlayerSet::One(owner),
                zone: ir::EventZone::Library,
            },
        filter: ir::ObjectFilter::Any,
    } = objects.as_ref()
    else {
        return Err(invalid(lowering));
    };
    let result = scope
        .result
        .filter(|id| *id != u32::MAX)
        .ok_or_else(|| invalid(lowering))?;
    if player(owner) != Some(binding.identity) || binding.revealed.replace(result).is_some() {
        return Err(invalid(lowering));
    }
    Ok(())
}

/// Each condition owns its predicate, independently of its branch bodies.
fn predicate(condition: &ir::Condition) -> Option<Predicate> {
    let ir::Condition::Compare {
        left: ir::Expr::CountObjects(objects),
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
    } = condition
    else {
        return None;
    };
    if let ir::ObjectSet::Observed(id) = objects.as_ref() {
        return Some(Predicate::Exists(id.0));
    }
    if let ir::ObjectSet::Matching {
        objects,
        filter: ir::ObjectFilter::Chosen(ir::ValueKind::CardName),
    } = objects.as_ref()
        && let ir::ObjectSet::Observed(id) = objects.as_ref()
    {
        return Some(Predicate::Named(id.0));
    }
    None
}

/// Lower one operation to its own typed operands, without reading neighbours.
fn fact(operation: &ir::Operation) -> Option<Fact> {
    if let ir::Operation::Move {
        objects: ir::ObjectSet::Observed(id),
        destination,
        qualifiers,
    } = operation
    {
        if !qualifiers.is_empty() {
            return None;
        }
        if let ir::MovementDestination::OwnersHand(arrival) = destination
            && arrival.counters.is_empty()
            && arrival.states.is_empty()
        {
            return Some(Fact::Move {
                result: id.0,
                hand: true,
            });
        }
        if let ir::MovementDestination::OwnersGraveyard(arrival) = destination
            && arrival.counters.is_empty()
            && arrival.states.is_empty()
        {
            return Some(Fact::Move {
                result: id.0,
                hand: false,
            });
        }
        return None;
    }
    if let ir::Operation::DealDamage {
        source: ir::ObjectRef::Source,
        recipients: ir::Recipients::Players(ir::PlayerSet::One(recipient)),
        amount: ir::Expr::Constant(amount),
        preventable: true,
        rider: None,
        additional,
    } = operation
        && additional.is_empty()
        && *amount >= 0
    {
        return Some(Fact::Damage {
            player: player(recipient)?,
            amount: *amount,
        });
    }
    None
}

fn instruction(instruction: &ir::Instruction) -> Option<Fact> {
    if let ir::Instruction::Effect { operation, .. } = instruction {
        return fact(operation);
    }
    if let ir::Instruction::If {
        condition,
        then,
        otherwise,
    } = instruction
    {
        return Some(Fact::Branch {
            test: predicate(condition)?,
            yes: facts(then)?,
            no: facts(otherwise)?,
        });
    }
    None
}

fn facts(program: &ir::Program) -> Option<Vec<Fact>> {
    program.instructions.iter().map(instruction).collect()
}

/// Match typed receipts to the deployed continuation's independent operand slots.
pub(super) fn conditional(
    lowering: &mut Lowering,
    scope: &mut Scope,
    node: &ir::Instruction,
) -> Lowered<()> {
    let invalid = |l: &mut Lowering| {
        l.refuse(
            "Instruction",
            node,
            NodeCapability::Engine("a named top-card test with these two moves"),
        )
    };
    let binding = scope.named_top.take().ok_or_else(|| invalid(lowering))?;
    let result = binding.revealed.ok_or_else(|| invalid(lowering))?;
    let branch = instruction(node).ok_or_else(|| invalid(lowering))?;
    // An empty observation makes both moves no-ops. A separate damage
    // instruction, however, must be guarded by the observation's existence.
    let (comparison, guarded) = match &branch {
        Fact::Branch {
            test: Predicate::Exists(exists),
            yes,
            no,
        } if *exists == result && no.is_empty() => (yes.as_slice(), true),
        Fact::Branch {
            test: Predicate::Named(_),
            ..
        } => (std::slice::from_ref(&branch), false),
        Fact::Branch {
            test: Predicate::Exists(_),
            ..
        }
        | Fact::Move { .. }
        | Fact::Damage { .. } => return Err(invalid(lowering)),
    };
    let [
        Fact::Branch {
            test: Predicate::Named(named),
            yes,
            no,
        },
    ] = comparison
    else {
        return Err(invalid(lowering));
    };
    let [
        Fact::Move {
            result: matching,
            hand: true,
        },
    ] = yes.as_slice()
    else {
        return Err(invalid(lowering));
    };
    let [
        Fact::Move {
            result: missed,
            hand: false,
        },
        tail @ ..,
    ] = no.as_slice()
    else {
        return Err(invalid(lowering));
    };
    let damage = match tail {
        [] => None,
        [Fact::Damage { player, amount }] if guarded && *player == binding.identity => {
            Some(*amount)
        }
        _ => return Err(invalid(lowering)),
    };
    if !scope.final_step
        || *named != result
        || *matching != result
        || *missed != result
        || !scope.emitter.named_top(binding.player, damage)
    {
        return Err(invalid(lowering));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizier_rules::{
        Capability, DecisionKind, Operation, ProposalKind, QueryKind, RegionKind, SelectorKind,
        ValueType,
    };

    fn source() -> crate::CardSource {
        serde_json::from_str(r#"{"oracle_id":"2fd5b7e5-496c-4f6d-85e0-256afb7544d1","name":"Vexing Arcanix","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{3}, {T}: Target player chooses a card name, then reveals the top card of their library. If that card has the chosen name, that player puts it into their hand. Otherwise, they put it into their graveyard and this artifact deals 2 damage to them."}"#).unwrap()
    }

    #[test]
    fn named_top_compiles_target_player_choice_and_observed_branches() {
        let reader = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, compiled) = reader.compile_with_path(&source(), &rules);
        assert_eq!(
            path,
            super::super::CompilePath::Node,
            "{:?}",
            reader.audit_nodes(&source())
        );
        let card = compiled.unwrap();
        let ability = &card.abilities[0];
        assert!(matches!(
            ability.spec.targets.as_slice(),
            [crate::TargetSpec {
                predicate: crate::TargetSpecPredicate::Player,
                ..
            }]
        ));
        let program = &ability.program;
        let [
            Operation::Select {
                out: options,
                selector: SelectorKind::CardNameOptions,
                ..
            },
            Operation::Choose {
                out: name,
                player,
                options: offered,
                kind: DecisionKind::NameCard,
                ..
            },
            Operation::ResolveRegion {
                out: library,
                kind: RegionKind::Library,
                owner: Some(owner),
                ..
            },
            Operation::ConstInt {
                out: count,
                value: 1,
            },
            Operation::Select {
                out: cards,
                selector: SelectorKind::TopObjectsInRegion,
                inputs: top,
                ..
            },
            Operation::Select {
                out: viewers,
                selector: SelectorKind::PlayersInTurnOrder,
                ..
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Reveal,
                inputs: revealed,
            },
            Operation::ResolveRegion {
                out: hand,
                kind: RegionKind::Hand,
                owner: Some(hand_owner),
                ..
            },
            Operation::ResolveRegion {
                out: graveyard,
                kind: RegionKind::Graveyard,
                owner: Some(grave_owner),
                ..
            },
            Operation::ConstInt {
                out: damage,
                value: 2,
            },
            Operation::ForEach {
                collection,
                item,
                operations,
                maximum: 1,
                ..
            },
            Operation::Return,
        ] = program.operations.as_slice()
        else {
            panic!("unexpected program: {program:?}")
        };
        assert_eq!(options, offered);
        assert_eq!((player, player, player), (owner, hand_owner, grave_owner));
        assert_eq!(top.as_slice(), &[*library, *count]);
        assert_eq!(revealed.as_slice(), &[*cards, *viewers]);
        assert_eq!(collection, cards);
        let [
            Operation::Query {
                out: matches,
                kind: QueryKind::ObjectHasCardName,
                inputs,
            },
            Operation::AsTarget { out: target, input },
            Operation::If {
                condition,
                then_operations,
                else_operations,
            },
        ] = operations.as_slice()
        else {
            panic!("unexpected branch")
        };
        assert_eq!(inputs.as_slice(), &[*item, *name]);
        assert_eq!(input, item);
        assert_eq!(condition, matches);
        assert!(
            matches!(then_operations.as_slice(), [Operation::ProposeEvent { kind: ProposalKind::ZoneMove, inputs }] if inputs.as_slice() == [*target, *hand, *player])
        );
        assert!(
            matches!(else_operations.as_slice(), [Operation::ProposeEvent { kind: ProposalKind::ZoneMove, inputs: moved }, Operation::ProposeEvent { kind: ProposalKind::Damage, inputs: dealt }] if moved.as_slice() == [*target, *graveyard, *player] && dealt.as_slice() == [*player, *damage])
        );
        vizier_rules::verify(program, &vizier_rules::NativeRegistry::default()).unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn named_top_direct_comparison_emits_only_the_two_moves() {
        let source: crate::CardSource = serde_json::from_str(
            r#"{"oracle_id":"f1ae89ff-b23b-44b2-a30c-6f2ae3216189","name":"Petra Sphinx","layout":"normal","mana_cost":"{2}{W}{W}{W}","type_line":"Creature — Sphinx","oracle_text":"{T}: Target player chooses a card name, then reveals the top card of their library. If that card has the chosen name, that player puts it into their hand. If it doesn't, the player puts it into their graveyard.","power":"3","toughness":"4"}"#,
        )
        .unwrap();
        let reader = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, compiled) = reader.compile_with_path(&source, &rules);
        assert_eq!(path, super::super::CompilePath::Node);
        let card = compiled.unwrap();
        let program = &card.abilities[0].program;
        assert!(
            !program
                .required_capabilities
                .contains(&Capability::DamageProposal)
        );
        let [
            ..,
            Operation::ForEach {
                operations,
                maximum: 1,
                ..
            },
            Operation::Return,
        ] = program.operations.as_slice()
        else {
            panic!("expected bounded comparison");
        };
        let Some(Operation::If {
            then_operations,
            else_operations,
            ..
        }) = operations.last()
        else {
            panic!("expected name test");
        };
        for branch in [then_operations, else_operations] {
            assert!(matches!(
                branch.as_slice(),
                [Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove,
                    ..
                }]
            ));
        }
        vizier_rules::verify(program, &vizier_rules::NativeRegistry::default()).unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn named_top_direct_comparison_requires_an_observed_move_on_both_paths() {
        let mut direct = branch()["args"]["then"]["instructions"][0].clone();
        assert!(!lower_branch(direct.clone()), "unguarded damage");
        direct["args"]["otherwise"]["instructions"]
            .as_array_mut()
            .unwrap()
            .pop();
        assert!(lower_branch(direct.clone()));
        let mut bad = direct.clone();
        bad["args"]["otherwise"]["instructions"][0]["args"]["operation"]["args"]["objects"]["args"] =
            1.into();
        assert!(!lower_branch(bad));
        let mut bad = direct.clone();
        bad["args"]["otherwise"] = direct["args"]["then"].clone();
        assert!(!lower_branch(bad));
        direct["args"]["otherwise"]["instructions"] = serde_json::json!([]);
        assert!(!lower_branch(direct));
    }

    fn branch() -> serde_json::Value {
        let observed = serde_json::json!({"kind":"Observed","args":0});
        let count = |set| serde_json::json!({"kind":"Compare","args":{"left":{"kind":"CountObjects","args":set},"test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":1}}}}});
        let movement = |destination: &str| serde_json::json!({"kind":"Effect","args":{"result":4_294_967_295_u32,"operation":{"kind":"Move","args":{"objects":observed,"destination":{(destination):{"counters":[],"states":[]}},"qualifiers":[]}}}});
        let damage = serde_json::json!({"kind":"Effect","args":{"result":4_294_967_294_u32,"operation":{"kind":"DealDamage","args":{"source":{"kind":"Source"},"recipients":{"kind":"Players","args":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}},"amount":{"kind":"Constant","args":2},"preventable":true,"rider":null,"additional":[]}}}});
        serde_json::json!({"kind":"If","args":{"condition":count(observed.clone()),"then":{"instructions":[{"kind":"If","args":{"condition":count(serde_json::json!({"kind":"Matching","args":{"objects":observed,"filter":{"kind":"Chosen","args":"CardName"}}})),"then":{"instructions":[movement("OwnersHand")]},"otherwise":{"instructions":[movement("OwnersGraveyard"),damage]}}}]},"otherwise":{"instructions":[]}}})
    }

    fn lower_branch(value: serde_json::Value) -> bool {
        let node = serde_json::from_value(value).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Activated,
            final_step: true,
            ..Scope::default()
        };
        let player = scope.emitter.target(ValueType::Player);
        scope.emitter.require(Capability::TargetValidation);
        scope.emitter.push(Operation::ValidateTarget {
            target: player,
            target_spec: 1,
        });
        scope.emitter.begin_body();
        scope.named_top = Some(Binding {
            player,
            identity: (0, 0),
            revealed: Some(0),
        });
        conditional(&mut Lowering::default(), &mut scope, &node).is_ok()
    }

    #[test]
    fn reveal_binds_the_chooser_library_and_its_own_result() {
        let mut scope = Scope {
            resolution: Resolution::Activated,
            whole_step: true,
            ..Scope::default()
        };
        let target = scope.emitter.target(ValueType::Player);
        scope.bindings.bind_target(0, 0, target, false);
        scope.emitter.require(Capability::TargetValidation);
        scope.emitter.push(Operation::ValidateTarget {
            target,
            target_spec: 1,
        });
        scope.emitter.begin_body();
        let choice: ir::Operation = serde_json::from_value(serde_json::json!({
            "kind":"ChooseValue","args":{"choosers":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}},
            "kind":"CardName","terms":{"count":{"Exactly":{"kind":"Constant","args":1}},"except":[],
            "options":[{"kind":"Term","args":{"family":"CardsInOracle","form":"AnyOracleCard","operands":[]}}],
            "ordered":false,"random":false,"secret":false,"unchosen":false}}
        })).unwrap();
        assert!(start(&mut scope, &choice));
        let reveal = serde_json::json!({
            "kind": "Reveal", "args": {"objects": {
                "kind": "Take", "args": {
                    "count": {"kind": "Constant", "args": 1}, "from": "Top",
                    "objects": {"kind": "Zone", "args": {
                        "kind": "Card", "filter": {"kind": "Any"},
                        "scope": {"Players": {"zone": "Library", "players": {
                            "kind": "One", "args": {"kind": "Target", "args": {"slot": 0, "index": 0}}
                        }}}
                    }}
                }
            }}
        });
        scope.result = Some(7);
        let mut wrong = reveal.clone();
        wrong["args"]["objects"]["args"]["objects"]["args"]["scope"]["Players"]["players"]["args"]
            ["args"]["slot"] = 1.into();
        let wrong = serde_json::from_value(wrong).unwrap();
        assert!(operation(&mut Lowering::default(), &mut scope, &wrong).is_err());
        let reveal = serde_json::from_value(reveal).unwrap();
        operation(&mut Lowering::default(), &mut scope, &reveal).unwrap();
        assert_eq!(scope.named_top.as_ref().unwrap().revealed, Some(7));
    }

    #[test]
    fn named_top_refuses_wrong_observation_and_recipient() {
        assert!(lower_branch(branch()));
        let mut bad = branch();
        bad["args"]["then"]["instructions"][0]["args"]["then"]["instructions"][0]["args"]["operation"]
            ["args"]["objects"]["args"] = 1.into();
        assert!(!lower_branch(bad));
        let mut bad = branch();
        bad["args"]["then"]["instructions"][0]["args"]["condition"]["args"]["left"]["args"]["args"]
            ["filter"]["args"] = "Color".into();
        assert!(!lower_branch(bad));
        let mut bad = branch();
        bad["args"]["then"]["instructions"][0]["args"]["otherwise"]["instructions"][1]["args"]["operation"]
            ["args"]["recipients"]["args"]["args"]["args"]["slot"] = 1.into();
        assert!(!lower_branch(bad));
        let mut bad = branch();
        bad["args"]["otherwise"]["instructions"] =
            bad["args"]["then"]["instructions"][0]["args"]["then"]["instructions"].clone();
        assert!(!lower_branch(bad));
    }
}
