//! The last rare instructions, changes, costs and ability kinds, and the near
//! misses that stay refused.
use super::CompilePath;
use super::context::Lowering;
use super::frame::{self, NodeAbility};
use super::tests::probe_source;
use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, DecisionKind, Operation, Program, QueryKind};

fn compile(type_line: &str, text: &str) -> Result<Program, String> {
    compile_at(type_line, "{1}", text)
}

fn compile_at(type_line: &str, mana_cost: &str, text: &str) -> Result<Program, String> {
    let mut source = probe_source(type_line, text);
    source.mana_cost = Some(mana_cost.to_owned());
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{text}");
    let card = card.map_err(|_| format!("{:?}", compiler.audit_nodes(&source)))?;
    let program = card.abilities.last().expect("an ability").program.clone();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    Ok(program)
}

/// How often the action stands in the program and in its blocks.
fn actions(operations: &[Operation], action: ActionKind) -> usize {
    operations
        .iter()
        .map(|operation| {
            usize::from(matches!(
                operation,
                Operation::ApplyAction { kind, .. } if *kind == action
            )) + vizier_rules::register_flow::blocks(operation)
                .into_iter()
                .map(|block| actions(block, action))
                .sum::<usize>()
        })
        .sum()
}

/// Rule 608.2c. A process with a number of runs marks its start once and its
/// repeat names the number.
#[test]
fn a_process_with_a_number_of_runs_goes_back_to_its_mark() {
    for (mana_cost, text) in [
        (
            "{1}",
            "Target opponent loses 5 life unless that player discards two cards or sacrifices a creature or planeswalker of their choice. Repeat this process once.",
        ),
        // The number of runs is the X of the spell's cost.
        (
            "{X}{B}{B}",
            "Repeat the following process X times. Each opponent loses 3 life unless that player sacrifices a nonland permanent of their choice or discards a card.",
        ),
    ] {
        let program = compile_at("Sorcery", mana_cost, text)
            .unwrap_or_else(|error| panic!("{text}: {error}"));
        assert_eq!(
            actions(&program.operations, ActionKind::ProcessStart),
            1,
            "{text}: {program:?}"
        );
        assert_eq!(
            actions(&program.operations, ActionKind::RepeatProcessCapped),
            1,
            "{text}: {program:?}"
        );
        assert_eq!(
            actions(&program.operations, ActionKind::RepeatProcess),
            0,
            "{text}: {program:?}"
        );
    }
}

/// Rule 111.11. A token that a name alone means is a dependency on the card of
/// that name, and the linker takes its definition from that card.
#[test]
fn a_token_that_a_name_means_is_the_card_of_that_name() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Creature",
        "When this creature enters, create a Mutavault token.",
    );
    let (_, card) = compiler.compile_with_path(&source, &rules);
    let card = card.unwrap_or_else(|_| panic!("{:?}", compiler.audit_nodes(&source)));
    assert_eq!(
        card.named_conjure_dependencies().collect::<Vec<_>>(),
        ["Mutavault"]
    );
    // The pack without that card has no definition of the token.
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    assert!(crate::build_catalog(vec![card], &linked).is_err());
}

/// Whether the program asks a question of this kind.
fn asks(program: &Program, kind: DecisionKind) -> bool {
    program.operations.iter().any(
        |operation| matches!(operation, Operation::Choose { kind: asked, .. } if *asked == kind),
    )
}

/// Rules 608.2d and 103.1. The new controller is chosen as the instruction is
/// performed, or read from the seats.
#[test]
fn a_new_controller_is_chosen_or_read_from_the_seats() {
    for text in [
        "{T}: Draw a card. An opponent gains control of this artifact.",
        "{T}: Draw a card. Choose another player. That player gains control of this artifact.",
    ] {
        let program = compile("Artifact", text).unwrap_or_else(|error| panic!("{text}: {error}"));
        assert!(asks(&program, DecisionKind::Player), "{text}: {program:?}");
    }
    let program = compile(
        "Artifact",
        "{T}: Draw a card. The player to your right gains control of this artifact.",
    )
    .unwrap();
    assert!(
        program.operations.iter().any(|operation| matches!(
            operation,
            Operation::Query {
                kind: QueryKind::PlayerSeatedAfter,
                ..
            }
        )),
        "{program:?}"
    );
}

/// Rule 400.7a. A change of the characteristics of a spell is a continuous
/// effect on the spell, which follows it to the permanent. Only the changes
/// that are not characteristics are a part of the spell record.
#[test]
fn a_characteristic_of_a_spell_is_no_part_of_its_record() {
    let text = "Target spell becomes colorless.";
    let colorless = compile("Instant", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    for program in [colorless, keywords_on_a_target_spell()] {
        assert!(
            !program
                .operations
                .iter()
                .any(|operation| matches!(operation, Operation::ChangeSpell { .. })),
            "{program:?}"
        );
    }
}

/// Deathtouch and lifelink on a target spell. The grammar prints no text for
/// this, so the tree states it.
fn keywords_on_a_target_spell() -> Program {
    let ability: ir::Ability = serde_json::from_value(serde_json::json!({
        "kind":"Spell","args":{
            "announcement":{"modes":null,"targets":[{
                "chooser":null,"constraints":[],
                "count":{"Exactly":{"kind":"Constant","args":1}},
                "distribute":null,"filter":{"kind":"Any"},
                "kind":{"Object":{"kind":"Spell","zones":["Stack"]}},
                "players":null,"slot":0}]},
            "body":{"instructions":[{"kind":"Effect","args":{
                "result":u32::MAX,
                "operation":{"kind":"ChangeSpell","args":{
                    "changes":[
                        {"kind":"GrantKeyword","args":{"kind":"Deathtouch"}},
                        {"kind":"GrantKeyword","args":{"kind":"Lifelink"}}],
                    "subject":{"One":{"kind":"Target","args":{"slot":0,"index":0}}}}}}}]}
        }
    }))
    .unwrap();
    let node = frame::lower_ability(&mut Lowering::default(), &ability).unwrap();
    let NodeAbility::Spell(body) = node else {
        panic!("a spell")
    };
    vizier_rules::verify(&body.program, &vizier_rules::NativeRegistry::default()).unwrap();
    body.program
}

/// Rule 408.1. The command zone is a destination like another zone.
#[test]
fn a_permanent_goes_to_the_command_zone() {
    compile(
        "Sorcery",
        "Target player returns each commander they control from the battlefield to the command zone.",
    )
    .unwrap();
}
