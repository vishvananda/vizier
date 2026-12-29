use crate::oracle_node::{CompilePath, tests::probe_source};
use vizier_content_magic::{
    AbilityLinkRole, CREATED_NEXT_LINK_ROLE, CREATED_WATCH_LINK_ROLE, TriggerEventKind,
};
use vizier_rules::{ActionKind, Operation};

/// The creator arms its linked child, and the catalog accepts the pair.
fn check_created(type_line: &str, text: &str, role: AbilityLinkRole, event: TriggerEventKind) {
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
    assert_eq!(card.abilities.len(), 2, "{text}");
    let creator = &card.abilities[0];
    let child = &card.abilities[1];
    assert!(creator.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::CreateDelayedTriggeredAbility,
            ..
        }
    )));
    assert_eq!(creator.link.unwrap().role, AbilityLinkRole::LinkedReference);
    assert_eq!(child.link.unwrap().group, creator.link.unwrap().group);
    assert_eq!(child.link.unwrap().role, role);
    assert!(!child.intrinsic);
    assert_eq!(child.spec.trigger.as_ref().unwrap().event, event);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn next_cast_watcher_is_a_once_child() {
    check_created(
        "Artifact",
        "{T}: When you next cast an instant or sorcery spell this turn, copy that spell. You may choose new targets for the copy.",
        CREATED_NEXT_LINK_ROLE,
        TriggerEventKind::SpellCast,
    );
}

#[test]
fn each_cast_watcher_is_a_recurring_child_of_a_spell() {
    check_created(
        "Sorcery",
        "Whenever you cast a creature spell this turn, draw a card.",
        CREATED_WATCH_LINK_ROLE,
        TriggerEventKind::SpellCast,
    );
}

#[test]
fn death_watcher_follows_a_continuous_effect() {
    check_created(
        "Sorcery",
        "All creatures get -2/-2 until end of turn. Whenever a creature dies this turn, you gain 1 life.",
        CREATED_WATCH_LINK_ROLE,
        TriggerEventKind::ZoneChange,
    );
}

#[test]
fn near_misses_still_refuse() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (type_line, text, slot) in [
        (
            "Artifact",
            "{T}: Whenever you draw a card this turn, you gain 1 life.",
            "created trigger event",
        ),
        (
            "Sorcery",
            "Destroy target creature. Whenever a creature dies this turn, you gain 1 life.",
            "created trigger after a state change",
        ),
        (
            "Sorcery",
            "Whenever a creature dies this turn, you gain 1 life. Draw a card.",
            "created trigger before a later instruction",
        ),
    ] {
        let source = probe_source(type_line, text);
        assert!(compiler.compile(&source, &rules).is_err(), "{text}");
        let audit = format!("{:?}", compiler.audit_nodes(&source));
        assert!(audit.contains(slot), "{text}: {audit}");
    }
}

#[test]
fn a_declaration_watcher_is_a_recurring_child() {
    for text in [
        "Whenever you attack this turn, you gain 1 life.",
        "Until your next turn, whenever a creature attacks you or a planeswalker you control, it gets -2/-0 until end of turn.",
    ] {
        check_created(
            "Sorcery",
            text,
            CREATED_WATCH_LINK_ROLE,
            TriggerEventKind::AttackersDeclared,
        );
    }
}

#[test]
fn combat_watcher_binds_its_dealer_for_optional_move_and_return() {
    check_created(
        "Creature — Frog Scout",
        "When this creature enters, target creature you control can't be blocked this turn. Whenever that creature deals combat damage this turn, you may exile it. If you do, return it to the battlefield under its owner's control.",
        CREATED_WATCH_LINK_ROLE,
        TriggerEventKind::Damage,
    );
}

#[test]
fn printed_lurker_compiles_with_its_exact_source() {
    let source: crate::CardSource =
        serde_json::from_str(include_str!("testdata/long-river-lurker.json")).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap_or_else(|_| panic!("{:?}", compiler.audit_nodes(&source)));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn watched_combat_dealer_is_a_retained_event_operand() {
    let source = probe_source(
        "Creature — Frog Scout",
        "When this creature enters, target creature you control can't be blocked this turn. Whenever that creature deals combat damage this turn, you may exile it. If you do, return it to the battlefield under its owner's control.",
    );
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card = compiler.compile(&source, &rules).unwrap();
    let child = card
        .abilities
        .iter()
        .find(|ability| {
            ability
                .link
                .is_some_and(|link| link.role == CREATED_WATCH_LINK_ROLE)
        })
        .unwrap();
    assert!(
        vizier_content_magic::event_parameter(
            &child.program,
            vizier_content_magic::EventRole::Dealer
        )
        .is_some()
    );
    let body = format!("{:?}", child.program.operations);
    assert!(body.contains("Choose"), "{body}");
    assert!(body.contains("ZoneMove"), "{body}");
}
