//! Counted and complete sacrifices (rules 101.4, 603.10a, 609.3, 701.21).

use super::CompilePath;
use super::tests::probe_source;
use vizier_content_magic::simultaneous_sacrifice::{
    SacrificeDomain, SacrificePair, SacrificeScope, decode, leads,
};
use vizier_rules::{ActionKind, Operation, Program};

fn programs(type_line: &str, text: &str) -> Vec<Program> {
    let mut source = probe_source(type_line, text);
    if type_line.contains("Creature") {
        source.power = Some("2".to_owned());
        source.toughness = Some("2".to_owned());
    }
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{text}: {:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap_or_else(|error| {
        panic!("{text}: {error:?} {:?}", compiler.audit_nodes(&source));
    });
    let programs = card
        .abilities
        .iter()
        .map(|ability| ability.program.clone())
        .collect();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    programs
}

fn pair(scope: SacrificeScope, domain: SacrificeDomain, count: u8) -> SacrificePair {
    SacrificePair {
        scope,
        domains: [domain, SacrificeDomain::Absent],
        count,
    }
}

fn applies(program: &Program, expected: ActionKind) -> bool {
    program
        .operations
        .iter()
        .any(|op| matches!(op, Operation::ApplyAction { kind, .. } if *kind == expected))
}

#[test]
fn a_counted_sacrifice_keeps_its_count_and_its_chooser() {
    for (type_line, text, expected) in [
        (
            "Sorcery",
            "Each player sacrifices two creatures of their choice.",
            pair(SacrificeScope::Players, SacrificeDomain::Creature, 2),
        ),
        (
            "Sorcery",
            "Each player sacrifices a creature of their choice.",
            pair(SacrificeScope::Players, SacrificeDomain::Creature, 1),
        ),
        (
            "Artifact",
            "When this artifact enters, each opponent sacrifices three creatures of their choice.",
            pair(SacrificeScope::Opponents, SacrificeDomain::Creature, 3),
        ),
        (
            "Artifact",
            "When this artifact enters, sacrifice two lands.",
            pair(SacrificeScope::Player, SacrificeDomain::Land, 2),
        ),
    ] {
        let programs = programs(type_line, text);
        let [program] = programs.as_slice() else {
            panic!("{text}: {programs:?}");
        };
        assert_eq!(decode(program), Some((expected, None)), "{text}");
    }
}

#[test]
fn a_target_or_event_player_chooses_their_own_counted_permanents() {
    for (type_line, text) in [
        (
            "Sorcery",
            "Target player sacrifices two creatures of their choice.",
        ),
        (
            "Creature — Beast",
            "Whenever this creature deals combat damage to a player, that player sacrifices two permanents of their choice.",
        ),
    ] {
        let programs = programs(type_line, text);
        let [program] = programs.as_slice() else {
            panic!("{text}: {programs:?}");
        };
        assert!(
            applies(program, ActionKind::SimultaneousSacrifice),
            "{text}"
        );
        assert!(leads(program), "{text}: {program:?}");
    }
}

#[test]
fn a_sacrifice_that_leads_its_program_keeps_the_later_instruction() {
    let text = "Each player sacrifices four lands of their choice. Node Probe deals 4 damage to each creature.";
    let programs = programs("Sorcery", text);
    let [program] = programs.as_slice() else {
        panic!("{programs:?}");
    };
    assert!(applies(program, ActionKind::SimultaneousSacrifice));
    assert!(leads(program), "{program:?}");
}

#[test]
fn a_complete_sacrifice_moves_one_batch_without_a_choice() {
    for (type_line, text) in [
        (
            "Enchantment",
            "When this enchantment enters, sacrifice all creatures you control.",
        ),
        (
            "Artifact",
            "When Node Probe leaves the battlefield, sacrifice all non-Ogre creatures you control.",
        ),
    ] {
        let programs = programs(type_line, text);
        let [program] = programs.as_slice() else {
            panic!("{text}: {programs:?}");
        };
        assert!(applies(program, ActionKind::BatchSacrifice), "{text}");
        assert!(!applies(program, ActionKind::SacrificeObject), "{text}");
    }
}

#[test]
fn created_tokens_are_sacrificed_only_while_their_controller_keeps_them() {
    for text in [
        "Create a 5/5 blue Wall creature token with defender. Sacrifice it at the beginning of the next end step.",
        "Create three 1/1 red Human creature tokens with haste. Sacrifice those tokens at the beginning of the next end step.",
    ] {
        let programs = programs("Instant", text);
        assert!(
            programs.contains(&vizier_content_magic::mobilize_program::sacrifice_program()),
            "{text}: {programs:?}"
        );
    }
}

#[test]
fn near_misses_stay_refused() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    {
        let (type_line, text) = (
            "Sorcery",
            "Each player sacrifices X creatures of their choice.",
        );
        let source = probe_source(type_line, text);
        let (_, card) = compiler.compile_with_path(&source, &rules);
        assert!(card.is_err(), "{text}");
    }
}
