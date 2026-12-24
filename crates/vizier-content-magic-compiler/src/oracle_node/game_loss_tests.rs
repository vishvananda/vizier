use super::{
    CompilePath,
    bindings::{Extent, Resolution, Scope},
    context::Lowering,
};
use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};

#[test]
fn source_death_game_loss_is_a_typed_trigger_action() {
    let source = super::tests::probe_source(
        "Enchantment",
        "When this enchantment is put into a graveyard from the battlefield, you lose the game.",
    );
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let program = &card.abilities[0].program;
    assert_eq!(program.kind, ProgramKind::TriggerResolution);
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ApplyAction { kind: ActionKind::LoseGame, inputs, .. }
            if inputs.len() == 1 && inputs[0].value_type == ValueType::Player
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

/// Rule 104.3e: any resolving instruction can make a player lose the game.
#[test]
fn a_resolving_spell_makes_its_caster_lose() {
    let source = super::tests::probe_source("Sorcery", "You lose the game.");
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let program = &card.abilities[0].program;
    assert_eq!(program.kind, ProgramKind::Resolution);
    assert!(
        program.operations.iter().any(|op| matches!(op,
            Operation::ApplyAction { kind: ActionKind::LoseGame, inputs, .. }
                if inputs.len() == 1 && inputs[0].value_type == ValueType::Player
        )),
        "{program:?}"
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn game_loss_refuses_a_set_of_players() {
    let everyone: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"Keyword", "args":{"action":"LoseGame", "actor":{"kind":"All"}}
    }))
    .unwrap();
    for resolution in [Resolution::Spell, Resolution::Triggered] {
        let mut scope = Scope {
            resolution,
            extent: Extent::Whole,
            ..Scope::default()
        };
        assert!(
            super::operation::lower_operation(&mut Lowering::default(), &mut scope, &everyone)
                .is_err()
        );
    }
}
