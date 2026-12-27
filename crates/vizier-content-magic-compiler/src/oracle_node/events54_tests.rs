//! Observers of an act of one creature: connive, fight and evolve.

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

/// Rules 701.14a, 701.50b and 702.100b: each act has its observer, and "that
/// creature" is the one that did it.
#[test]
fn an_act_of_one_creature_has_an_observer_that_names_it() {
    for (type_line, text, act) in [
        (
            "Enchantment",
            "Whenever a creature you control connives, put a +1/+1 counter on that creature.",
            ObjectAct::Connives,
        ),
        (
            "Enchantment",
            "Whenever a creature you control fights, put two +1/+1 counters on it at the \
             beginning of the next end step.",
            ObjectAct::Fights,
        ),
        (
            "Creature — Mutant",
            "Whenever this creature evolves, create a token that's a copy of it.",
            ObjectAct::Evolves,
        ),
    ] {
        assert_eq!(acts(type_line, text), [act], "{text}");
    }
}

/// The act of a pair that has no observer still refuses.
#[test]
fn an_act_without_a_record_is_refused() {
    let text = "Whenever this creature mentors a creature, draw a card.";
    assert!(compile("Creature — Mutant", text).is_err());
}

/// Rules 603.12 and 701.23b: a search is made also when it finds nothing, so
/// the shuffle after it reports "when you search your library this way".
#[test]
fn a_search_and_shuffle_is_an_event_that_happened() {
    let text = "Search your library for a basic land card or Town card, put it onto the \
                battlefield tapped, then shuffle. When you search your library this way, put a \
                +1/+1 counter on target creature you control.";
    assert!(compile("Instant", text).is_ok(), "{text}");
}

/// Rules 505.1a and 603.7b: the schedule of the next main phase of this turn
/// is an engine schedule.
#[test]
fn a_schedule_of_a_main_phase_of_this_turn_lowers() {
    let text = "Whenever this creature attacks, add {R} at the beginning of your next main \
                phase this turn.";
    assert!(compile("Creature", text).is_ok(), "{text}");
}

/// Rules 603.7 and 511.2: a set of targets is held for a return at end of
/// combat.
#[test]
fn a_return_of_targets_at_end_of_combat_lowers() {
    let text = "Whenever this creature attacks, up to one target attacking creature gets +2/+0 \
                until end of turn. Return that creature to its owner's hand at end of combat.";
    assert!(compile("Creature", text).is_ok(), "{text}");
}
