//! Faults that scenario writers found on real cards, and their near misses.
use super::CompilePath;
use vizier_rules::choice_prefix::reads_count_after_change;

/// Whether the one program of the sorcery reads a count after an effect.
fn counts_after_effect(text: &str) -> bool {
    let source = super::tests::probe_source("Sorcery", text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap();
    let [ability] = card.abilities.as_slice() else {
        panic!("one ability: {:?}", card.abilities);
    };
    reads_count_after_change(&ability.program)
}

#[test]
fn a_hand_size_after_a_draw_needs_the_instruction_cursor() {
    assert!(counts_after_effect(
        "Draw a card. Target creature gets +X/+X until end of turn, where X is the number of cards in your hand.",
    ));
    // The count stands before the effect, so the first state answers it.
    assert!(!counts_after_effect(
        "You gain life equal to the number of cards in your hand. Draw a card.",
    ));
}

#[test]
fn a_paragraph_after_a_list_of_modes_ends_every_mode() {
    let card = compile_one_spell(
        "Choose one —\n• Target nonsnow permanent becomes snow until end of turn.\n• Target snow permanent isn't snow until end of turn.\nDraw a card at the beginning of the next turn's upkeep.",
    );
    let spells = card
        .abilities
        .iter()
        .filter(|ability| ability.spec.kind == crate::AbilityKind::Spell)
        .count();
    let linked = card
        .abilities
        .iter()
        .filter(|ability| ability.syntax_form == "internal.scheduled_resolution")
        .count();
    // Both modes schedule the draw, and one linked child serves them.
    assert_eq!((spells, linked), (1, 1), "{:?}", card.abilities);
}

fn compile_one_spell(text: &str) -> crate::CompiledCard {
    let source = super::tests::probe_source("Instant", text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    result.unwrap()
}
