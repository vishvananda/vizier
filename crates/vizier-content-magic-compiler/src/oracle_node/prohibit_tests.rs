//! Prohibitions that hold the shared object predicate or bind a described
//! set of players (rule 101.2).

use crate::gather::Gather as _;
use vizier_content_magic::{
    DefinitionCatalog, StaticOperation, StaticRestriction, decode_static_operation,
    decode_static_restriction,
};
use vizier_rules::{ProhibitedAct, ProhibitedPlayers};

use super::CompilePath;

fn source(type_line: &str, text: &str) -> crate::CardSource {
    super::tests::probe_source(type_line, text)
}

fn catalog(type_line: &str, text: &str) -> DefinitionCatalog {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source(type_line, text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    catalog
}

fn refused(type_line: &str, text: &str) -> bool {
    crate::OracleGrammarCompiler::shared()
        .unwrap()
        .audit_nodes(&source(type_line, text))
        .expect("readable faces")
        .iter()
        .any(|audit| !audit.refusals.is_empty())
}

fn restrictions(catalog: &DefinitionCatalog) -> Vec<StaticRestriction> {
    catalog
        .abilities
        .iter()
        .flat_map(|ability| &ability.programs.continuous)
        .filter_map(|program| catalog.program(*program))
        .filter_map(|program| decode_static_restriction(program).ok())
        .gather()
}

#[test]
fn a_spell_prohibition_keeps_its_casters_and_filter() {
    for (text, expected) in [
        (
            "You can't cast creature spells.",
            ProhibitedPlayers::Controller,
        ),
        (
            "Your opponents can't cast blue creature spells.",
            ProhibitedPlayers::Opponents,
        ),
    ] {
        let found = restrictions(&catalog("Creature — Bear", text));
        assert!(
            matches!(found.as_slice(), [StaticRestriction::Prohibition {
                act: ProhibitedAct::CastSpell(players),
                predicate: Some(_),
                words,
            }] if *players == expected && words.is_empty()),
            "{text}: {found:?}"
        );
    }
    // The zone a spell is cast from is an operand of the prohibition.
    assert!(!refused(
        "Creature — Bear",
        "Players can't cast spells from graveyards or libraries."
    ));
}

#[test]
fn a_game_prohibition_binds_the_printed_players() {
    let found = restrictions(&catalog(
        "Creature — Angel",
        "You can't lose the game and your opponents can't win the game.",
    ));
    for act in [
        ProhibitedAct::LoseGame(ProhibitedPlayers::Controller),
        ProhibitedAct::WinGame(ProhibitedPlayers::Opponents),
    ] {
        assert!(
            found.contains(&StaticRestriction::Prohibition {
                act,
                predicate: None,
                words: Vec::new(),
            }),
            "{found:?}"
        );
    }
    assert_eq!(
        restrictions(&catalog(
            "Creature — Bear",
            "Your opponents can't gain life."
        )),
        [StaticRestriction::Prohibition {
            act: ProhibitedAct::GainLife(ProhibitedPlayers::Opponents),
            predicate: None,
            words: Vec::new(),
        }]
    );
    // The rule for every player keeps its own restriction.
    assert_eq!(
        restrictions(&catalog("Enchantment", "Players can't gain life.")),
        [StaticRestriction::PlayersCantGainLife]
    );
    assert_eq!(
        restrictions(&catalog("Enchantment", "Players can't draw cards.")),
        [StaticRestriction::Prohibition {
            act: ProhibitedAct::Draw(ProhibitedPlayers::EachPlayer),
            predicate: None,
            words: Vec::new(),
        }]
    );
}

#[test]
fn a_temporary_block_prohibition_holds_the_blockers_filter() {
    for text in [
        "{1}: This creature can't be blocked this turn except by creatures with haste.",
        "{3}: This creature can't be blocked by creatures with power 2 or less this turn.",
        "{0}: This creature can't be blocked this turn except by Walls.",
        "{1}: Target creature can't be blocked this turn except by Spirits.",
    ] {
        let catalog = catalog("Creature — Bear", text);
        let operations = catalog
            .abilities
            .iter()
            .flat_map(|ability| &ability.programs.continuous)
            .map(|program| decode_static_operation(catalog.program(*program).expect(text)))
            .gather::<Vec<_>>();
        assert!(
            matches!(
                operations.as_slice(),
                [Ok(StaticOperation::CantBeBlockedByObjects { .. })]
            ),
            "{text}: {operations:?}"
        );
    }
}

/// A set that can gain members is not one captured attacker, so the rule
/// keeps the predicates of both sides (rules 509.1b and 611.2c). "Except by
/// black creatures" forbids each blocker that is no black creature.
#[test]
fn a_temporary_block_rule_between_described_sets_keeps_both_predicates() {
    use vizier_content_magic::ColorSet;
    use vizier_rules::{LiveRule, ObjectPredicate, ProhibitedAct};
    let catalog = catalog(
        "Instant",
        "Black creatures you control can't be blocked this turn except by black creatures.",
    );
    let operations = catalog
        .abilities
        .iter()
        .flat_map(|ability| &ability.programs.continuous)
        .map(|program| decode_static_operation(catalog.program(*program).expect("linked")))
        .gather::<Vec<_>>();
    let [
        Ok(StaticOperation::RuleMatching {
            act: ProhibitedAct::Live(LiveRule::CantBeBlockedByDescribed, _),
            blockers: Some(blockers),
            ..
        }),
    ] = operations.as_slice()
    else {
        panic!("{operations:?}");
    };
    let mut black = ColorSet::default();
    black.insert(crate::ManaColor::Black);
    let ObjectPredicate::Not(excepted) = &blockers.members else {
        panic!("{:?}", blockers.members);
    };
    let ObjectPredicate::All(atoms) = excepted.as_ref() else {
        panic!("{excepted:?}");
    };
    assert_eq!(atoms.len(), 2, "{atoms:?}");
    for atom in [
        ObjectPredicate::Colors(black.bits()),
        ObjectPredicate::CardTypes(crate::PermanentType::Creature.runtime_bit()),
    ] {
        assert!(atoms.contains(&atom), "{atoms:?}");
    }
    // A player's set has no predicate on the other side of the block.
    assert!(refused(
        "Instant",
        "Black creatures you control can't be blocked this turn except by enchanted creatures."
    ));
}
