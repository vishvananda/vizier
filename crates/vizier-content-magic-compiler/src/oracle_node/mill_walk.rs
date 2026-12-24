//! A bounded mill counts cards that arrive, after replacements (701.17).
//! A later choice can see only creatures from this operation's receipt.
use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use ir::{Instruction, ObjectFilter, ObjectSet, Operation, PlayerRef, PlayerSet};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

pub(super) fn start(scope: &mut Scope, operation: &Operation) -> bool {
    let Operation::MillUntil {
        actor:
            PlayerSet::One(PlayerRef::Target {
                slot: ir::TargetSlot(0),
                index: 0,
            }),
        cards: ObjectFilter::CardType(CardType::Creature),
        at_most: ir::Expr::AnnouncedX,
    } = operation
    else {
        return false;
    };
    if scope.resolution != Resolution::Activated
        || !scope.whole_step
        || scope.final_step
        || !scope.bindings.single_player_target()
        || !scope
            .bindings
            .sole_target(0)
            .is_some_and(|target| scope.emitter.validated_target_prefix(target.register))
    {
        return false;
    }
    scope.milled_creatures = scope.result.filter(|id| *id != u32::MAX);
    scope.milled_creatures.is_some()
}

fn arrivals(objects: &ObjectSet) -> Option<u32> {
    let ObjectSet::Matching {
        objects,
        filter: ObjectFilter::CardType(CardType::Creature),
    } = objects
    else {
        return None;
    };
    let ObjectSet::TransitionWhere {
        phase: ir::ObjectPhase::After,
        result,
        from: None,
        to: Some(ir::EventZone::Graveyard),
    } = objects.as_ref()
    else {
        return None;
    };
    Some(result.0)
}

fn positive(condition: &ir::Condition) -> Option<u32> {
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
    arrivals(objects)
}

#[derive(Default)]
enum Continuation {
    #[default]
    Started,
    SourceSacrificed,
    Chosen(u32),
    Returned,
}

impl Continuation {
    fn apply(self, receipt: u32, instruction: &Instruction) -> Option<Self> {
        let Instruction::Effect { result, operation } = instruction else {
            return None;
        };
        match (self, operation) {
            (
                Self::Started,
                Operation::Sacrifice {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    objects: ObjectSet::One(ir::ObjectRef::Source),
                    choose: None,
                },
            ) => Some(Self::SourceSacrificed),
            (
                Self::SourceSacrificed,
                Operation::ChooseObjects {
                    player: PlayerRef::AbilityController,
                    objects,
                    count: ir::Count::AsManyAsCan(ir::Expr::Constant(1)),
                    constraints,
                },
            ) if constraints.is_empty()
                && arrivals(objects) == Some(receipt)
                && result.0 != receipt
                && result.0 != u32::MAX =>
            {
                Some(Self::Chosen(result.0))
            }
            (
                Self::Chosen(selected),
                Operation::Move {
                    objects: ObjectSet::Selected(id),
                    destination:
                        ir::MovementDestination::Battlefield {
                            controller: ir::EntryController::Player(PlayerRef::AbilityController),
                            arrival:
                                ir::BattlefieldArrival {
                                    controller: None,
                                    tapped: false,
                                    counters,
                                    states,
                                },
                        },
                    qualifiers,
                },
            ) if selected == id.0
                && counters.is_empty()
                && states.is_empty()
                && qualifiers.is_empty() =>
            {
                Some(Self::Returned)
            }
            _ => None,
        }
    }
}

pub(super) fn conditional(
    lowering: &mut Lowering,
    scope: &mut Scope,
    receipt: u32,
    instruction: &Instruction,
) -> Lowered<()> {
    let invalid = |l: &mut Lowering| {
        l.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("creature arrival after mill"),
        )
    };
    let Instruction::If {
        condition,
        then,
        otherwise,
    } = instruction
    else {
        return Err(invalid(lowering));
    };
    if !scope.final_step
        || !otherwise.instructions.is_empty()
        || positive(condition) != Some(receipt)
        || !scope
            .bindings
            .sole_target(0)
            .is_some_and(|t| scope.emitter.validated_target_prefix(t.register))
    {
        return Err(invalid(lowering));
    }
    let outcome = then
        .instructions
        .iter()
        .try_fold(Continuation::default(), |stage, next| {
            stage.apply(receipt, next)
        });
    if !matches!(outcome, Some(Continuation::Returned)) {
        return Err(invalid(lowering));
    }
    let mut emitter = super::emit::Emitter::default();
    let program = vizier_content_magic::library_mill_walk::program();
    if scope.announced_x() != program.parameters.get(1).copied()
        || !emitter.install_unbound_sole_program(program)
    {
        return Err(invalid(lowering));
    }
    scope.keyword_actions.insert("Mill");
    scope.emitter = emitter;
    Ok(())
}

#[test]
fn bounded_mill_preserves_the_arrival_and_selection_receipts() {
    let syntax:serde_json::Value=serde_json::from_str(r#"{"instructions":[{"args":{"operation":{"args":{"choose":null,"objects":{"args":{"kind":"Source"},"kind":"One"},"players":{"args":{"kind":"AbilityController"},"kind":"One"}},"kind":"Sacrifice"},"result":4294967295},"kind":"Effect"},{"args":{"operation":{"args":{"constraints":[],"count":{"AsManyAsCan":{"args":1,"kind":"Constant"}},"objects":{"args":{"filter":{"args":"Creature","kind":"CardType"},"objects":{"args":{"from":null,"phase":"After","result":0,"to":"Graveyard"},"kind":"TransitionWhere"}},"kind":"Matching"},"player":{"kind":"AbilityController"}},"kind":"ChooseObjects"},"result":1},"kind":"Effect"},{"args":{"operation":{"args":{"destination":{"Battlefield":{"arrival":{"controller":null,"counters":[],"states":[],"tapped":false},"controller":{"Player":{"kind":"AbilityController"}}}},"objects":{"args":1,"kind":"Selected"},"qualifiers":[]},"kind":"Move"},"result":4294967294},"kind":"Effect"}]}"#).unwrap();
    let accepts = |v: serde_json::Value| {
        let body: ir::Program = serde_json::from_value(v).unwrap();
        matches!(
            body.instructions
                .iter()
                .try_fold(Continuation::default(), |stage, i| stage.apply(0, i)),
            Some(Continuation::Returned)
        )
    };
    assert!(accepts(syntax.clone()));
    for (path, replacement) in [
        (
            "/instructions/1/args/operation/args/objects/args/objects/args/result",
            serde_json::json!(4),
        ),
        (
            "/instructions/1/args/operation/args/objects/args/objects/args/phase",
            serde_json::json!("Before"),
        ),
        (
            "/instructions/2/args/operation/args/objects/args",
            serde_json::json!(2),
        ),
        (
            "/instructions/2/args/operation/args/destination/Battlefield/arrival/tapped",
            serde_json::json!(true),
        ),
    ] {
        let mut wrong = syntax.clone();
        *wrong.pointer_mut(path).unwrap() = replacement;
        assert!(!accepts(wrong), "{path}");
    }
}

#[test]
fn bounded_mill_uses_the_deployed_procedure() {
    use crate::oracle_node::CompilePath;
    let source:crate::CardSource=serde_json::from_str(r#"{"keywords":["Mill"],"name":"Helm of Obedience","oracle_id":"16cadebf-c484-41f8-9e38-5c2c528f5b54","type_line":"Artifact","oracle_text":"{X}, {T}: Target opponent mills a card, then repeats this process until a creature card or X cards have been put into their graveyard this way, whichever comes first. If one or more creature cards were put into that graveyard this way, sacrifice this artifact and put one of them onto the battlefield under your control. X can't be 0.","mana_cost":"{4}","layout":"normal"}"#).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    assert_eq!(
        card.abilities[0].program,
        vizier_content_magic::library_mill_walk::program()
    );
}
