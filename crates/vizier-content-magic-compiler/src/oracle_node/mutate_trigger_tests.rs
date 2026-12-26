//! "Whenever this creature mutates" (rule 702.140d).

use crate::{CardSource, OracleGrammarCompiler, TriggerEventKind, TriggerSpec, TriggerSubject};

fn compile(text: &str) -> Option<Vec<TriggerSpec>> {
    let source: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000070214", "name": "Mutate Probe",
        "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Beast",
        "power": "1", "toughness": "1", "oracle_text": text, "keywords": [],
    }))
    .unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let (_, card) = compiler.compile_with_path(&source, &ruleset);
    let card = card.ok()?;
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card.clone()], &linked)
        .unwrap_or_else(|error| panic!("catalog {text}: {error:?}"));
    Some(
        card.abilities
            .into_iter()
            .filter_map(|ability| ability.spec.trigger)
            .collect(),
    )
}

#[test]
fn the_source_observes_its_own_mutation() {
    let specs = compile("Whenever this creature mutates, draw a card.").unwrap();
    let [spec] = specs.as_slice() else {
        panic!("one trigger: {specs:?}");
    };
    assert_eq!(spec.event, TriggerEventKind::Mutates);
    assert_eq!(spec.subject, TriggerSubject::Source);
}

#[test]
fn a_watcher_describes_the_creature_that_mutated() {
    let specs = compile(
        "Whenever a creature you control mutates, put a +1/+1 counter on that creature and you \
         gain 2 life.",
    )
    .unwrap();
    let [spec] = specs.as_slice() else {
        panic!("one trigger: {specs:?}");
    };
    assert_eq!(spec.event, TriggerEventKind::Mutates);
    assert_eq!(spec.subject, TriggerSubject::Any);
    assert!(spec.object_filter.is_some());
}

#[test]
fn the_source_counts_its_own_mutations() {
    let specs = compile(
        "Whenever this creature mutates, you gain X life, where X is the number of times this \
         creature has mutated.",
    )
    .unwrap();
    assert_eq!(specs.len(), 1);
}
