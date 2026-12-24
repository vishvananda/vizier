//! Conditions on one object in a resolving body.
use super::super::CompilePath;
use super::super::tests::probe_source;

fn compiled(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&probe_source(type_line, text), &rules);
    let card = result.map_err(|error| format!("{error:?}"))?;
    assert_eq!(path, CompilePath::Node, "{text}");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    Ok(card)
}

fn assert_lowers(type_line: &str, texts: &[&str]) {
    for text in texts {
        if let Err(error) = compiled(type_line, text) {
            panic!("refused: {text}: {error}");
        }
    }
}

#[test]
fn what_an_object_is_outlasts_its_departure() {
    assert_lowers(
        "Sorcery",
        &[
            "Destroy target land. If that land was nonbasic, Node Probe deals 2 damage to the land's controller.",
            "Destroy target artifact. If its mana value was 1 or less, draw a card.",
            "Node Probe deals 3 damage to target creature. If that creature is an enchantment, Node Probe deals 3 damage to that creature's controller.",
            "Exile target card from a graveyard. If it was a creature card, you gain 3 life.",
        ],
    );
}

#[test]
fn what_an_object_has_is_read_before_the_first_move() {
    assert_lowers(
        "Instant",
        &[
            "Destroy target creature. If it wasn't attacking, its controller draws a card.",
            "Return target creature to its owner's hand. If it was tapped, draw a card.",
        ],
    );
}

#[test]
fn a_changed_fact_is_read_at_its_instruction() {
    assert_lowers(
        "Instant",
        &[
            // The first instruction changes the power that the second reads.
            "Target creature gets -2/-2 until end of turn. Draw a card if that creature's power is 2 or less.",
            "Put a +1/+1 counter on target creature. Then if that creature has toughness 6 or greater, draw a card.",
            // The first instruction changes a type or a color.
            "Target creature becomes blue until end of turn. If that creature is red, draw a card.",
        ],
    );
}

#[test]
fn the_event_subject_keeps_its_types() {
    assert_lowers(
        "Creature — Elemental",
        &[
            "Whenever a land you control enters, this creature deals 1 damage to each opponent. If that land is a Mountain, add {R}.",
        ],
    );
}

#[test]
fn an_optional_target_is_tested_through_its_group() {
    assert_lowers(
        "Creature — Wizard",
        &[
            "When this creature enters, exile up to one target card from a graveyard. If a creature card was exiled this way, you gain 2 life.",
        ],
    );
}
