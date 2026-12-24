//! Acts of players at their observers, and the near misses that stay refused.
use super::CompilePath;
use crate::{PlayerAction, TriggerEventKind, TriggerSubject};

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

fn admitted(type_line: &str, text: &str) -> crate::CompiledCard {
    let card = compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    card
}

/// Rules 701.23, 701.30, 701.62, 702.24 and 719.3: each act has its own
/// observer.
#[test]
fn an_act_of_a_player_has_an_observer() {
    for (text, action) in [
        (
            "Whenever an opponent searches their library, you gain 1 life.",
            PlayerAction::SearchLibrary,
        ),
        (
            "Whenever you face a dilemma, draw a card.",
            PlayerAction::FaceDilemma,
        ),
        (
            "Whenever you manifest dread, you gain 1 life.",
            PlayerAction::ManifestDread,
        ),
        ("Whenever you clash, you gain 1 life.", PlayerAction::Clash),
        (
            "Whenever you clash and win, you may draw a card.",
            PlayerAction::WinClash,
        ),
        (
            "When a player doesn't pay this enchantment's cumulative upkeep, you gain 1 life.",
            PlayerAction::DeclineCumulativeUpkeep,
        ),
        (
            "Whenever you pay this enchantment's cumulative upkeep, you gain 1 life.",
            PlayerAction::PayCumulativeUpkeep,
        ),
    ] {
        let card = admitted("Enchantment", text);
        let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
        assert_eq!(
            trigger.event,
            TriggerEventKind::PlayerAction(action),
            "{text}"
        );
        let about_source = matches!(
            action,
            PlayerAction::PayCumulativeUpkeep | PlayerAction::DeclineCumulativeUpkeep
        );
        assert_eq!(
            trigger.subject == TriggerSubject::Source,
            about_source,
            "{text}"
        );
    }
}

/// Acts that the engine does not record stay refused.
#[test]
fn an_act_without_a_commit_point_stays_refused() {
    for text in [
        "Whenever you forage, you gain 1 life.",
        "Whenever you investigate, you gain 1 life.",
        "Whenever you set a scheme in motion, you gain 1 life.",
    ] {
        assert!(compile("Enchantment", text).is_err(), "{text}");
    }
}
