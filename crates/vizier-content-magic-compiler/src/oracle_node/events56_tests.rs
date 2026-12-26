//! Conditions about the counters put on an object this turn.

use super::CompilePath;
use super::tests::probe_source;
use vizier_rules::{ObjectPredicate, Operation};

/// The counter records that the card's programs ask, as who put them and
/// whether a kind is named, or none when the card is refused.
fn puts(text: &str) -> Option<Vec<(bool, bool)>> {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&probe_source("Creature — Elf", text), &rules);
    let card = result.ok()?;
    assert_eq!(path, CompilePath::Node, "{text}");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let mut asked = Vec::new();
    let mut read = |predicate: &ObjectPredicate| {
        predicate.visit(&mut |atom| {
            if let ObjectPredicate::CountersPut { by, kind } = atom {
                asked.push((by.is_some(), kind.is_some()));
            }
        });
    };
    for program in &catalog.programs {
        for operation in &program.operations {
            if let Operation::SelectMatching { predicate, .. } = operation {
                read(predicate);
            }
        }
    }
    for ability in &catalog.abilities {
        for contribution in &ability.static_contributions {
            if let Some(definition) = &contribution.selector.predicate {
                read(&definition.predicate);
            }
        }
    }
    Some(asked)
}

#[test]
fn counters_put_this_turn_keep_who_put_them_and_their_kind() {
    let you = "At the beginning of each end step, if you put a counter on this creature this \
               turn, draw a card.";
    let asked = puts(you).expect(you);
    assert!(!asked.is_empty() && asked.iter().all(|one| *one == (true, false)));
    let anyone = "At the beginning of your end step, if a counter was put on this creature this \
                  turn, draw a card.";
    let asked = puts(anyone).expect(anyone);
    assert!(!asked.is_empty() && asked.iter().all(|one| *one == (false, false)));
    let kind = "Each creature you control that you've put one or more +1/+1 counters on this \
                turn has hexproof.";
    assert_eq!(puts(kind), Some(vec![(true, true)]));
}

#[test]
fn a_record_of_removed_counters_stays_refused() {
    let removed = "At the beginning of your end step, if an oil counter was removed from a \
                   permanent you controlled this turn, draw a card.";
    assert_eq!(puts(removed), None);
}

#[test]
fn two_instructions_read_the_creature_that_the_equipped_creature_damaged() {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let text = "Whenever equipped creature deals damage to a creature, tap that creature. \
                That creature doesn't untap during its controller's untap step for as long as \
                this Equipment remains on the battlefield.\nEquip {2}";
    let source = probe_source("Artifact — Equipment", text);
    let (path, result) = grammar.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{text}");
    assert!(result.is_ok(), "{text}");
}
