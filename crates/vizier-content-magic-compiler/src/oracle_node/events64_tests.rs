//! Conditions of an intervening "if" that name the player of the event.

use super::CompilePath;

fn compile(text: &str) -> Result<crate::CompiledCard, String> {
    let source = super::tests::probe_source("Creature — Elf Scout", text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    if path == CompilePath::Node {
        result.map_err(|error| format!("{error:?}"))
    } else {
        Err(format!("{path:?}: {result:?}"))
    }
}

/// Rules 508.1 and 603.4: "if they aren't attacking you" names the player who
/// declares the attack, so the observer stores that player.
#[test]
fn an_attack_condition_names_the_player_who_attacks() {
    let text = "Whenever a player attacks, if they aren't attacking you, that player chooses an \
                attacking creature. It gets +2/+0 until end of turn.";
    let card = compile(text).unwrap_or_else(|error| panic!("{error}"));
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
