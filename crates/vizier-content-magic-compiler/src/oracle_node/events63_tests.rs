//! Acts of one permanent that a keyword completes.

use super::CompilePath;
use crate::TriggerEventKind;
use vizier_content_magic::ObjectAct;

fn compile(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let source = super::tests::probe_source(type_line, text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    if path == CompilePath::Node {
        result.map_err(|error| format!("{error:?}"))
    } else {
        Err(format!("{path:?}: {result:?}"))
    }
}

fn acts(type_line: &str, text: &str) -> Vec<ObjectAct> {
    let card = compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    catalog
        .abilities
        .iter()
        .filter_map(|ability| {
            if let TriggerEventKind::ObjectAct(act) = ability.trigger.as_ref()?.event {
                Some(act)
            } else {
                None
            }
        })
        .collect()
}

/// Rules 702.122e, 702.149c, 702.30a, 702.194a and 701.44a: each of these
/// acts has its observer.
#[test]
fn an_act_that_a_keyword_completes_has_an_observer() {
    for (type_line, text, act) in [
        (
            "Artifact — Vehicle",
            "Whenever this Vehicle becomes crewed, draw a card.",
            ObjectAct::BecomesCrewed,
        ),
        (
            "Creature — Soldier",
            "Whenever this creature trains, draw a card.",
            ObjectAct::Trains,
        ),
        (
            "Legendary Creature — Spy",
            "Whenever this creature becomes tapped to pay a teamwork cost, draw a card.",
            ObjectAct::TappedForTeamwork,
        ),
        (
            "Creature — Efreet",
            "When this creature's echo cost is paid, each opponent may draw up to three cards.",
            ObjectAct::EchoPaid,
        ),
        (
            "Creature — Scout",
            "Whenever a creature you control explores a land card, draw a card.",
            ObjectAct::ExploresLand,
        ),
        (
            "Creature — Scout",
            "Whenever a creature you control explores a nonland card, draw a card.",
            ObjectAct::ExploresNonland,
        ),
    ] {
        assert_eq!(acts(type_line, text), [act], "{text}");
    }
}
