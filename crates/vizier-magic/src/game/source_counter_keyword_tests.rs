//! Keyword counters derive abilities while present and disappear with the last counter.
use crate::game::{MagicOutcome, test_support};
use crate::state::{ObjectReference, RuleTag, RulesSource};
use vizier_content_magic::GrantedKeyword;
use vizier_core::{MatchId, PlayerId};

pub(in crate::game) fn keyword_counters_derive_and_remove_only_their_named_ability() {
    let keywords = GrantedKeyword::COUNTERS
        .iter()
        .map(|(_, keyword)| keyword.oracle_name())
        .collect::<Vec<_>>();
    let keyword_definitions = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000c210",
        "name": "Keyword Counter Registry Witness", "layout": "normal",
        "type_line": "Creature", "mana_cost": "{0}", "power": "2", "toughness": "3",
        "oracle_text": keywords.join("\n"), "keywords": keywords,
    });
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000c209",
        "name": "Generic Keyword Counter Subject", "layout": "normal",
        "type_line": "Creature", "mana_cost": "{0}", "power": "2", "toughness": "3",
    });
    check_counter_keywords(&format!(
        "{}\n{keyword_definitions}\n{source}",
        test_support::CARDS
    ));
    let forest = test_support::CARDS
        .lines()
        .find(|line| line.contains(test_support::FOREST))
        .expect("basic Forest for battlefield setup");
    check_counter_keywords(&format!("{forest}\n{source}"));
}

fn check_counter_keywords(cards: &str) {
    let (mut engine, _, mut driver, subjects, _) = test_support::setup_battlefield(
        MatchId([209; 16]),
        cards,
        &["00000000-0000-4000-8000-00000000c209"],
        &[],
    );
    let subject = subjects[0];
    for &(counter, keyword) in GrantedKeyword::COUNTERS {
        let keyword_id = engine
            .card_pack()
            .catalog()
            .registries
            .keywords
            .id_for(keyword.oracle_name())
            .unwrap();
        for (amount, present) in [(1, true), (1, true), (-1, true), (-1, false)] {
            let mut events = Vec::new();
            super::change(
                &engine,
                &ObjectReference::Live(subject),
                counter.runtime_tag(),
                amount,
                &mut events,
            )
            .unwrap();
            let outcome = engine.commit(
                driver.meta(&engine, PlayerId(1)),
                RulesSource::Rule(RuleTag(997)),
                events,
            );
            assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
            driver.next_command += 1;
            let current = engine.current_characteristics(subject).unwrap();
            assert_eq!(
                current.keywords.contains(&keyword_id),
                present,
                "{counter:?} {amount}"
            );
            assert_eq!(current.power.unwrap().get(), 2);
            assert_eq!(current.toughness.unwrap().get(), 3);
            assert_eq!(current.keywords.len(), usize::from(present));
            driver.checkpoint(&engine);
        }
    }
}
