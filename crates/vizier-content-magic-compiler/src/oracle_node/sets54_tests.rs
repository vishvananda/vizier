//! Tests of the readings of filters, sets, targets and values: a cost with two
//! forms that show one object.

use super::CompilePath;
use super::tests::probe_source;
use crate::OracleGrammarCompiler;

fn compile(type_line: &str, text: &str) -> (CompilePath, Result<(), String>) {
    let rules = crate::default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&probe_source(type_line, text), &rules);
    (
        path,
        result.map(drop).map_err(|coverage| format!("{coverage:?}")),
    )
}

fn accepts(type_line: &str, text: &str) {
    let (path, result) = compile(type_line, text);
    assert_eq!(path, CompilePath::Node, "{text}");
    assert_eq!(result, Ok(()), "{text}");
}

fn refuses(type_line: &str, text: &str) {
    let (_, result) = compile(type_line, text);
    assert!(result.is_err(), "accepted {text}");
}

#[test]
fn one_resolution_reads_the_object_that_either_form_of_the_cost_shows() {
    accepts(
        "Sorcery",
        "As an additional cost to cast this spell, choose a creature you control or reveal a creature card from your hand.\nNode Probe deals damage equal to the power of the creature you chose or the card you revealed to target creature.",
    );
    accepts(
        "Instant",
        "As an additional cost to cast this spell, choose a creature you control or a warped creature card you own in exile.\nNode Probe deals damage equal to the power of the chosen creature or card to target creature.",
    );
}

#[test]
fn forms_of_a_cost_with_different_resolutions_stay_refused() {
    refuses(
        "Sorcery",
        "As an additional cost to cast this spell, sacrifice a creature or sacrifice a modified creature. (Equipment, Auras you control, and counters are modifications.)\nDestroy target creature or planeswalker. If the modified creature was sacrificed, draw a card.",
    );
}

#[test]
fn an_aura_of_any_land_returns_after_its_land_like_one_of_a_basic_land() {
    accepts(
        "Enchantment — Aura",
        "Enchant land\nWhen enchanted land is put into a graveyard, you may return this card from your graveyard to your hand.",
    );
    refuses(
        "Enchantment — Aura",
        "Enchant artifact\nWhen enchanted artifact is put into a graveyard, you may return this card from your graveyard to your hand.",
    );
}
