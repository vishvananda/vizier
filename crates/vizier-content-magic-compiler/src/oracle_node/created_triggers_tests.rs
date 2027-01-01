//! Created and delayed triggers in each place of their creator (rules 603.7
//! and 603.12), with the near misses that must still refuse.

use super::{CompilePath, tests::probe_source};
use vizier_rules::{ActionKind, Operation, SCHEDULED_REFERENCE_CAPTURE};

/// Compile one text and check that its catalog is valid. Returns whether the
/// creator captured the object beside the captures of its other effects.
fn accepted(type_line: &str, text: &str) -> bool {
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
    let card = result.unwrap();
    assert!(
        card.abilities
            .iter()
            .any(|ability| { ability.program.operations.iter().any(creates_schedule) }),
        "{text}"
    );
    let apart = card.abilities.iter().any(|ability| {
        ability
            .program
            .captures
            .iter()
            .any(|capture| capture.tag == SCHEDULED_REFERENCE_CAPTURE)
    });
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    apart
}

fn creates_schedule(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            ..
        }
    ) || vizier_rules::register_flow::blocks(operation)
        .into_iter()
        .any(|block| block.iter().any(creates_schedule))
}

fn refused(type_line: &str, text: &str, capability: &str) {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(type_line, text);
    assert!(compiler.compile(&source, &rules).is_err(), "{text}");
    let audit = format!("{:?}", compiler.audit_nodes(&source));
    assert!(audit.contains(capability), "{text}: {audit}");
}

#[test]
fn a_target_of_an_earlier_instruction_is_captured_apart() {
    assert!(accepted(
        "Sorcery",
        "Gain control of target creature. Untap that creature. It gains haste until end of turn. Sacrifice it at the beginning of the next end step.",
    ));
}

#[test]
fn an_optional_part_creates_the_delayed_trigger() {
    accepted(
        "Enchantment",
        "At the beginning of combat on your turn, you may have target creature you control get +2/+0 and gain haste until end of turn. If you do, sacrifice it at the beginning of the next end step.",
    );
}

#[test]
fn a_step_without_a_schedule_names_the_engine_gap() {
    assert!(accepted(
        "Sorcery",
        "Target player exiles all cards from their hand face down. At the beginning of the end step of that player's next turn, that player returns those cards to their hand.",
    ));
    refused(
        "Creature — Turtle",
        "Whenever this creature attacks, exile it. Return it to the battlefield under your control tapped and attacking at the beginning of the declare attackers step on your next turn.",
        "schedule at that step or turn",
    );
}

/// Compile one text that creates a reflexive trigger and check its catalog.
fn reflexive(type_line: &str, text: &str) {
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
    let card = result.unwrap();
    assert!(
        card.abilities.iter().any(|ability| ability
            .link
            .as_ref()
            .is_some_and(|link| link.role == vizier_content_magic::REFLEXIVE_LINK_ROLE)),
        "{text}"
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn a_performed_sacrifice_arms_a_reflexive_trigger() {
    for (type_line, text) in [
        (
            "Creature — Elemental Knight",
            "When this creature enters, you may sacrifice another creature. When you do, destroy target creature an opponent controls.",
        ),
        (
            "Land",
            "When this land enters, sacrifice it. When you do, search your library for a basic Forest, Plains, or Island card, put it onto the battlefield tapped, then shuffle and you gain 1 life.",
        ),
        // The exile already has its result when the trigger reads it.
        (
            "Creature — Zombie",
            "When this creature dies, you may exile it. When you do, return target creature card from your graveyard to your hand.",
        ),
    ] {
        reflexive(type_line, text);
    }
}

#[test]
fn a_reflexive_trigger_can_have_modes() {
    reflexive(
        "Creature — Angel",
        "At the beginning of combat on your turn, you may pay {E}{E}. When you do, choose one —\n• This creature gains vigilance and lifelink until end of turn.\n• Other creatures you control get +1/+1 until end of turn.",
    );
}

/// A resolution that cast nothing has given a watcher of casts nothing to
/// miss (rule 603.7a).
#[test]
fn a_watcher_of_casts_follows_a_state_change() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for text in [
        "Whenever this creature deals combat damage to a player, create a Treasure token. When you next cast an instant or sorcery spell this turn, copy that spell. You may choose new targets for the copy.",
        // The payment is in the program, and the watcher is in its branch.
        "Whenever this creature attacks, you may pay {2}. If you do, when you next cast an instant or sorcery spell this turn, copy that spell. You may choose new targets for the copy.",
    ] {
        let source = probe_source("Creature — Human Warrior", text);
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{text}: {:?}",
            compiler.audit_nodes(&source)
        );
        assert!(result.is_ok(), "{text}: {:?}", result.err());
    }
}

/// The pump by an announced number has the captures of a pump by power, so
/// the delayed body takes its own capture (rule 603.7c).
#[test]
fn a_pumped_target_is_destroyed_by_the_delayed_trigger() {
    assert!(accepted(
        "Artifact",
        "{X}, {T}: Target creature you control gets +X/+X until end of turn. Destroy it at the beginning of the next end step.",
    ));
}
