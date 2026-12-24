//! Keyword actions of rule 701 and the other named actions.

use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Operation, ProgramKind};

use super::CompilePath;
use super::bindings::{Resolution, Scope};
use super::context::{Lowering, NodeCapability};
use crate::{CardSource, OracleGrammarCompiler};

fn compile(kind: &str, text: &str) -> crate::CompiledCard {
    let source: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000d101", "name": "Die Probe",
        "layout": "normal", "mana_cost": "{0}", "type_line": kind,
        "oracle_text": text, "keywords": [],
    }))
    .unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &ruleset);
    let card = card.unwrap_or_else(|e| panic!("{text}: {e:?}"));
    assert_eq!(path, CompilePath::Node, "{text}");
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card.clone()], &linked)
        .unwrap_or_else(|e| panic!("catalog {text}: {e:?}"));
    card
}

fn operations(card: &crate::CompiledCard) -> Vec<Operation> {
    card.abilities
        .iter()
        .flat_map(|ability| ability.program.operations.clone())
        .collect()
}

fn rolls(operations: &[Operation]) -> usize {
    operations
        .iter()
        .filter(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::RollDie,
                    ..
                }
            )
        })
        .count()
}

#[test]
fn a_die_result_is_loaded_after_the_roll_and_used_as_a_number() {
    let card = compile(
        "Sorcery",
        "Roll a six-sided die. You gain life equal to the result.",
    );
    let operations = operations(&card);
    assert_eq!(rolls(&operations), 1);
    let roll = operations
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::RollDie,
                    ..
                }
            )
        })
        .unwrap();
    assert!(matches!(
        operations.get(roll + 1),
        Some(Operation::LoadCapture {
            capture_tag: vizier_rules::DIE_RESULT_CAPTURE,
            ..
        })
    ));
}

#[test]
fn a_results_table_is_one_conditional_instruction_for_each_row() {
    let card = compile(
        "Sorcery",
        "Roll a d20.\n1—9 | You gain 1 life.\n10—19 | You gain 2 life.\n20 | You gain 5 life.",
    );
    let operations = operations(&card);
    assert_eq!(rolls(&operations), 1);
    assert_eq!(
        operations
            .iter()
            .filter(|operation| matches!(operation, Operation::If { .. }))
            .count(),
        3
    );
}

#[test]
fn a_modifier_that_reads_the_game_is_read_once() {
    let card = compile(
        "Sorcery",
        "Roll a d20 and add the number of cards in your hand.\n1—14 | Draw a card.\n15+ | You gain 1 life.",
    );
    let additions = operations(&card)
        .iter()
        .filter(|operation| matches!(operation, Operation::CheckedAdd { .. }))
        .count();
    assert_eq!(additions, 1);
}

fn controller() -> ir::PlayerSet {
    ir::PlayerSet::One(ir::PlayerRef::AbilityController)
}

fn refusal(action: &ir::KeywordAction) -> Vec<NodeCapability> {
    let actor = controller();
    let operation = ir::Operation::Keyword {
        actor: actor.clone(),
        action: action.clone(),
    };
    let mut lowering = Lowering::default();
    let mut scope = Scope {
        resolution: Resolution::Spell,
        ..Scope::default()
    };
    assert!(
        super::keyword_action::lower_keyword(&mut lowering, &mut scope, &operation, &actor, action)
            .is_err()
    );
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert_eq!(rolls(&program.operations), 0);
    lowering
        .into_refusals()
        .iter()
        .map(|refusal| refusal.capability)
        .collect()
}

#[test]
fn several_dice_are_one_roll_and_ordered_dice_name_their_engine_gap() {
    let card = compile(
        "Sorcery",
        "Roll three six-sided dice. For each different result, create a 1/1 white Clown Robot artifact creature token.",
    );
    let operations = operations(&card);
    assert_eq!(rolls(&operations), 0);
    let several = operations
        .iter()
        .filter(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::RollDice,
                    ..
                }
            )
        })
        .count();
    assert_eq!(several, 1);
    assert_eq!(
        refusal(&ir::KeywordAction::RollTwoInOrder { sides: 6 }),
        vec![NodeCapability::Engine("order of two die results")]
    );
}

fn designations(card: &crate::CompiledCard) -> Vec<bool> {
    let operations = operations(card);
    operations
        .iter()
        .filter_map(|operation| {
            let Operation::ApplyAction {
                kind: ActionKind::MakeDayOrNight,
                inputs,
                ..
            } = operation
            else {
                return None;
            };
            operations.iter().find_map(|constant| {
                let Operation::ConstBool { out, value } = constant else {
                    return None;
                };
                inputs.contains(out).then_some(*value)
            })
        })
        .collect()
}

#[test]
fn an_instruction_names_the_designation_that_the_game_gains() {
    assert_eq!(
        designations(&compile("Sorcery", "It becomes night.")),
        vec![true]
    );
    assert_eq!(
        designations(&compile("Sorcery", "It becomes day.")),
        vec![false]
    );
}

#[test]
fn ending_the_combat_phase_names_the_missing_procedure() {
    assert_eq!(
        refusal(&ir::KeywordAction::EndCombat),
        vec![NodeCapability::Engine(
            "no procedure that ends the combat phase"
        )]
    );
}

#[test]
fn an_effect_makes_a_target_attacker_blocked() {
    let card = compile(
        "Instant",
        "Cast this spell only during combat after blockers are declared.\nTarget unblocked attacking creature becomes blocked.\nDraw a card.",
    );
    assert!(operations(&card).iter().any(|operation| matches!(
        operation,
        Operation::ConstCombatMembership {
            value: vizier_rules::CombatMembershipKind::BecomeBlocked,
            ..
        }
    )));
}

#[test]
fn an_ability_turns_its_source_face_down() {
    let card = compile("Creature — Wall", "{3}: Turn this creature face down.");
    assert!(operations(&card).iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::TurnFaceDown,
            ..
        }
    )));
}

#[test]
fn an_instruction_saddles_the_named_permanent() {
    let card = compile(
        "Artifact",
        "{2}, {T}: Target Mount you control becomes saddled until end of turn. Activate only as a sorcery.",
    );
    assert!(operations(&card).iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::BecomeSaddled,
            ..
        }
    )));
}

#[test]
fn an_action_that_the_engine_lacks_names_the_missing_part() {
    for (action, missing) in [
        (
            ir::KeywordAction::Forage,
            "no choice between the two ways to forage",
        ),
        (
            ir::KeywordAction::DrawGame,
            "no action that ends the game as a draw",
        ),
        (
            ir::KeywordAction::ChooseProtection,
            "no choice of a protection quality",
        ),
    ] {
        assert_eq!(refusal(&action), vec![NodeCapability::Engine(missing)]);
    }
}
