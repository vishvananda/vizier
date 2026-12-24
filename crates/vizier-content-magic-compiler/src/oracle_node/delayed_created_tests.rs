//! What a resolving effect remembers for an ability or duration that waits for
//! a later event (rules 603.7 and 610.3).

use crate::oracle_node::{CompilePath, tests::probe_source};
use vizier_content_magic::{
    AbilityLinkRole, CREATED_WATCH_LINK_ROLE, DamageRecorded, TriggerSubject,
};
use vizier_rules::{ActionKind, Operation};

use crate::gather::Gather as _;

/// "When that creature dies" arms one linked child that watches any departure
/// of the recorded object, with no filter of its own.
fn check_death_watcher(type_line: &str, text: &str) {
    check_death_watcher_of(&probe_source(type_line, text));
}

fn check_death_watcher_of(source: &crate::CardSource) {
    let text = source.oracle_text.as_deref().unwrap_or_default();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{text}: {:?}",
        compiler.audit_nodes(source)
    );
    let card = result.unwrap_or_else(|_| panic!("{:?}", compiler.audit_nodes(source)));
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
    assert_eq!(child.link.unwrap().role, CREATED_WATCH_LINK_ROLE);
    assert_eq!(creator.link.unwrap().role, AbilityLinkRole::LinkedReference);
    let trigger = child.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.subject, TriggerSubject::Any);
    assert_eq!(trigger.object_filter, None, "{text}");
    assert_eq!(trigger.from_zone, Some(crate::AbilityZone::Battlefield));
    assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Graveyard));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn death_of_the_announced_creature_takes_ordinary_payloads() {
    for (type_line, text) in [
        (
            "Instant",
            "Target creature you control gains deathtouch and lifelink until end of turn. When that creature dies this turn, create a 2/2 black and green Elf creature token.",
        ),
        (
            "Instant",
            "Target creature gets +2/+0 until end of turn. When that creature dies this turn, you draw a card.",
        ),
        (
            "Sorcery",
            "Choose target creature an opponent controls. When that creature dies this turn, you gain 3 life. Target creature you control fights that creature.",
        ),
        (
            "Instant",
            "Node Probe deals 2 damage to target creature. When that creature dies this turn, Node Probe deals 3 damage to the creature's controller.",
        ),
        (
            "Instant",
            "Put a -1/-1 counter on target creature. When that creature dies this turn, its controller gets a poison counter.",
        ),
        (
            "Instant",
            "When target creature dies this turn, return that card to the battlefield under its owner's control.",
        ),
    ] {
        check_death_watcher(type_line, text);
    }
}

/// A fight moves no permanent, so the creature that activated the ability is
/// still there to be recorded. State-based actions destroy it only after the
/// resolution (rules 608.2 and 704.3).
#[test]
fn death_of_the_source_is_watched_after_its_fight() {
    let mut source = probe_source(
        "Creature",
        "{2}: This creature fights another target creature you control. When this creature dies this turn, draw a card.",
    );
    source.power = Some("2".into());
    source.toughness = Some("2".into());
    check_death_watcher_of(&source);
}

#[test]
fn death_watcher_near_misses_still_refuse() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    // The watched creature may already have left.
    let text = "Destroy target creature. When that creature dies this turn, draw a card.";
    let source = probe_source("Instant", text);
    assert!(compiler.compile(&source, &rules).is_err(), "{text}");
    let audit = format!("{:?}", compiler.audit_nodes(&source));
    assert!(
        audit.contains("created trigger after a state change"),
        "{text}: {audit}"
    );
}

fn manages_linked_exile(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| {
        if let Operation::ForEach { operations, .. } = operation {
            return manages_linked_exile(operations);
        }
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ManageLinkedExile,
                ..
            }
        )
    })
}

#[test]
fn temporary_exile_stands_beside_other_instructions() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (type_line, text) in [
        (
            "Enchantment",
            "When this enchantment enters, exile target creature an opponent controls until this enchantment leaves the battlefield. You gain 2 life.",
        ),
        (
            "Enchantment",
            "When this enchantment enters, you may exile target creature with toughness 3 or greater until this enchantment leaves the battlefield.",
        ),
        (
            "Creature",
            "When this creature enters, exile up to one other target non-Fox creature until this creature leaves the battlefield.",
        ),
        (
            "Creature",
            "{2}{W}, {T}: Exile another target creature until this creature leaves the battlefield.",
        ),
        (
            "Creature",
            "Whenever this creature is dealt damage, exile target creature an opponent controls until this creature leaves the battlefield.",
        ),
    ] {
        let source = probe_source(type_line, text);
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{text}: {:?}",
            compiler.audit_nodes(&source)
        );
        let card = result.unwrap_or_else(|_| panic!("{:?}", compiler.audit_nodes(&source)));
        assert!(
            manages_linked_exile(&card.abilities[0].program.operations),
            "{text}"
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn temporary_exile_near_misses_still_refuse() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    // A set that is exiled first is one procedure with one marker
    // (rules 610.3c and 610.3d).
    let set = probe_source(
        "Enchantment",
        "When this enchantment enters, exile each nonland permanent with mana value 2 or less until this enchantment leaves the battlefield.",
    );
    let (path, result) = compiler.compile_with_path(&set, &rules);
    assert_eq!(path, CompilePath::Node, "{:?}", compiler.audit_nodes(&set));
    let card = result.unwrap();
    let applied: Vec<(ActionKind, usize)> = card.abilities[0]
        .program
        .operations
        .iter()
        .filter_map(|operation| {
            if let Operation::ApplyAction { kind, inputs, .. } = operation {
                Some((*kind, inputs.len()))
            } else {
                None
            }
        })
        .gather();
    assert_eq!(applied, [(ActionKind::ManageLinkedExileSet, 1)]);
    for (type_line, text, reason) in [
        (
            "Enchantment",
            "When this enchantment enters, you gain 2 life. Exile each nonland permanent with mana value 2 or less until this enchantment leaves the battlefield.",
            "temporary exile planned after another change",
        ),
        (
            "Enchantment",
            "When this enchantment enters, you gain 2 life. Exile target creature an opponent controls until this enchantment leaves the battlefield.",
            "temporary exile planned after another change",
        ),
    ] {
        let source = probe_source(type_line, text);
        assert!(compiler.compile(&source, &rules).is_err(), "{text}");
        let audit = format!("{:?}", compiler.audit_nodes(&source));
        assert!(audit.contains(reason), "{text}: {audit}");
    }
}

/// A created damage watcher is one linked child that observes as a printed
/// damage trigger does.
fn check_damage_watcher(type_line: &str, text: &str, recorded: Option<DamageRecorded>) {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(type_line, text);
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{text}: {:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap_or_else(|_| panic!("{:?}", compiler.audit_nodes(&source)));
    let child = card
        .abilities
        .iter()
        .find(|ability| {
            ability
                .link
                .is_some_and(|link| link.role == CREATED_WATCH_LINK_ROLE)
        })
        .unwrap_or_else(|| panic!("{text}: no created watcher"));
    let subject = child.spec.trigger.as_ref().unwrap().subject;
    if let TriggerSubject::MatchingDamage(watch) = subject {
        assert_eq!(
            watch.recorded,
            recorded.unwrap_or(DamageRecorded::Nothing),
            "{text}"
        );
    } else {
        assert_eq!(subject, TriggerSubject::ControlledCreatureCombatDamage);
        assert_eq!(recorded, None, "{text}");
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn damage_watchers_use_the_printed_damage_observers() {
    for (type_line, text, recorded) in [
        (
            "Instant",
            "Until end of turn, whenever target creature deals damage, you gain that much life.\nDraw a card.",
            Some(DamageRecorded::Dealer),
        ),
        (
            "Instant",
            "Choose target Wall creature. Whenever that creature is dealt damage by an attacking creature this turn, you gain that much life.",
            Some(DamageRecorded::Recipient),
        ),
        (
            "Creature",
            "{1}{R}: Until end of turn, whenever a creature you control with power 2 or less deals combat damage to a player, draw a card.",
            None,
        ),
        (
            "Creature",
            "When this creature enters, until end of turn, whenever a creature you control deals combat damage to a player, investigate.",
            None,
        ),
    ] {
        check_damage_watcher(type_line, text, recorded);
    }
}

#[test]
fn damage_watcher_near_misses_still_refuse() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (type_line, text) in [
        // The body reads the dealer, and a damage watch stores no object.
        (
            "Creature",
            "{T}: Whenever target creature deals damage this turn, return it to its owner's hand.",
        ),
        // The watcher would exist after damage that it must not see.
        (
            "Sorcery",
            "This spell deals 2 damage to any target. Until end of turn, whenever a creature you control deals combat damage to a player, draw a card.",
        ),
    ] {
        let source = probe_source(type_line, text);
        assert!(compiler.compile(&source, &rules).is_err(), "{text}");
    }
}

#[test]
fn a_target_returns_at_the_next_end_step() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let text = "{3}, {T}: Target creature you control gets +2/+2 until end of turn. Return it to its owner's hand at the beginning of the next end step.";
    let source = probe_source("Artifact", text);
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap_or_else(|_| panic!("{:?}", compiler.audit_nodes(&source)));
    assert_eq!(card.abilities.len(), 2);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
