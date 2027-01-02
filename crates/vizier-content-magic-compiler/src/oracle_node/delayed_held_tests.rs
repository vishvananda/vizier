use super::CompilePath;
use super::tests::probe_source;
use vizier_rules::CaptureKind;

/// The card of these sentences, with a catalog that the engine admits.
fn catalog(line: &str, text: &str) -> vizier_content_magic::DefinitionCatalog {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&probe_source(line, text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    catalog
}

fn refused(line: &str, text: &str, gap: &str) {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (_, result) = grammar.compile_with_path(&probe_source(line, text), &rules);
    let reason = format!("{:?}", result.unwrap_err());
    assert!(reason.contains(gap), "{text}: {reason}");
}

#[test]
fn a_delayed_trigger_keeps_its_source_after_an_earlier_move() {
    let catalog = catalog(
        "Land",
        "{1}, {T}: Search your library for a basic land card, put that card onto the battlefield tapped, then shuffle. Return this land to its owner's hand at the beginning of the next cleanup step.",
    );
    let kept = catalog
        .programs
        .iter()
        .flat_map(|program| &program.captures)
        .filter(|capture| capture.kind == CaptureKind::SourceAtCreation)
        .count();
    assert_eq!(kept, 1);
}

#[test]
fn another_object_is_not_kept_after_an_earlier_move() {
    refused(
        "Artifact",
        "{1}, {T}: Exile target creature. At the beginning of the next end step, that creature's controller draws a card.",
        "delayed trigger of an object after a move",
    );
}

#[test]
fn a_creature_that_a_payment_put_onto_the_battlefield_attacking_is_kept() {
    for end in [
        "Return that creature to your hand",
        "Sacrifice that creature",
    ] {
        catalog(
            "Creature — Boar",
            &format!(
                "Whenever this creature attacks, you may put a creature card from your hand onto the battlefield tapped and attacking. {end} at the beginning of the next end step."
            ),
        );
    }
}
