//! Created triggers, unchosen modes and trigger limits, each with a near miss.
use crate::oracle_node::{CompilePath, tests::probe_source};
use vizier_content_magic::{CREATED_WATCH_LINK_ROLE, TriggerEventKind};

fn compiled(type_line: &str, text: &str) -> crate::CompiledCard {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(type_line, text);
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap_or_else(|_| panic!("{:?}", compiler.audit_nodes(&source)));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    card
}

fn refused(type_line: &str, text: &str, gap: &str) {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let audit = format!("{:?}", compiler.audit_nodes(&probe_source(type_line, text)));
    assert!(audit.contains(gap), "{text}: {audit}");
}

#[test]
fn a_block_watcher_is_a_recurring_child() {
    let card = compiled(
        "Instant",
        "Until end of turn, whenever a creature an opponent controls blocks, draw a card.",
    );
    let [creator, child] = card.abilities.as_slice() else {
        panic!("{:?}", card.abilities);
    };
    assert_eq!(creator.link.unwrap().group, child.link.unwrap().group);
    assert_eq!(child.link.unwrap().role, CREATED_WATCH_LINK_ROLE);
    assert_eq!(
        child.spec.trigger.as_ref().unwrap().event,
        TriggerEventKind::BecomesBlocking
    );
}

#[test]
fn unchosen_modes_record_their_history() {
    for (history, words) in [
        (crate::ModeHistory::ThisTurn, "this turn "),
        (crate::ModeHistory::ThisGame, ""),
    ] {
        let text = format!(
            "Whenever another creature you control enters, choose one that hasn't been chosen \
             {words}\u{2014}\n\u{2022} Put a +1/+1 counter on this artifact.\n\u{2022} You gain 2 life."
        );
        let card = compiled("Artifact", &text);
        let choice = card.abilities[0].spec.mode_choice.as_ref().unwrap();
        assert_eq!(choice.extension.unchosen, Some(history), "{text}");
    }
    let card = compiled(
        "Artifact",
        "When this artifact enters, choose one \u{2014}\n\u{2022} Draw a card.\n\u{2022} You gain 2 life.",
    );
    let choice = card.abilities[0].spec.mode_choice.as_ref().unwrap();
    assert_eq!(choice.extension.unchosen, None);
}

#[test]
fn a_tap_trigger_and_a_life_trigger_take_a_turn_limit() {
    compiled(
        "Artifact",
        "Whenever this artifact becomes tapped, you gain 1 life. This ability triggers only once each turn.",
    );
    compiled(
        "Artifact",
        "Whenever you gain life, draw a card. This ability triggers only once each turn.",
    );
    compiled(
        "Artifact",
        "Whenever this artifact becomes tapped, you gain 1 life. This ability triggers only once.",
    );
    // The condition is beside the limit, so the one use is spent only when
    // the ability triggers (rule 603.4).
    compiled(
        "Creature \u{2014} Human Survivor",
        "Survival \u{2014} At the beginning of your second main phase, if this creature is tapped, put a flying counter on it. This ability triggers only once.",
    );
}

#[test]
fn a_mode_of_an_ability_cannot_copy_a_target_spell() {
    refused(
        "Artifact",
        "Whenever you cast an instant or sorcery spell, choose one that hasn't been chosen \u{2014}\n\u{2022} Draw a card.\n\u{2022} Copy target instant or sorcery spell you control. You may choose new targets for the copy.",
        "a copy of a target spell in a mode of an ability",
    );
}
