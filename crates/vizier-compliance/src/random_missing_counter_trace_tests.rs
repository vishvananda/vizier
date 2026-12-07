//! RNG receipt checks complement the portable final-counter assertions.

use crate::{CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input};
use vizier_content_magic::CounterKind;
use vizier_magic::state::MagicEventKind;

#[test]
fn sampled_counter_receipt_uses_the_live_missing_domain() {
    const SINGLETON: &str = include_str!(
        "../../../compliance/cases/foundation/random-missing-counters/keyword-without-counter.mtg"
    );
    const EXHAUSTED: &str = include_str!(
        "../../../compliance/cases/foundation/random-missing-counters/whitelist-exhausted.mtg"
    );
    let two_missing = SINGLETON.replace("\"trample\": 1, ", "");
    let compiler = CasePackCompiler::for_named_cards(&["Crystalline Giant", "Flight"])
        .expect("printed card source");
    for (source, candidates) in [
        (SINGLETON, &[CounterKind::Flying][..]),
        (&two_missing, &[CounterKind::Flying, CounterKind::Trample]),
        (EXHAUSTED, &[]),
    ] {
        let parsed = parse_input(source, "random-missing-counter.mtg").expect("case parses");
        let pack = compiler.compile_fixture(&parsed).expect("case pack");
        let input = elaborate_input(parsed, &pack).expect("typed input");
        let executed = execute_fixture(build_fixture(&input, pack).expect("fixture"), &input)
            .expect("resolving combat trigger");
        let mut events = executed
            .fixture
            .engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events);
        let outcome = events.find_map(|event| match &event.kind {
            MagicEventKind::RandomOutcome(outcome) => Some(outcome.draw),
            _ => None,
        });
        if candidates.is_empty() {
            assert!(outcome.is_none(), "empty domain must not consume RNG");
            continue;
        }
        let draw = outcome.expect("one random index is committed");
        assert_eq!(draw.domain, candidates.len() as u64);
        let selected = candidates[usize::try_from(draw.result).unwrap()];
        let selected = vizier_magic::counter_kind_id(selected);
        let mut placements = Vec::new();
        for event in events {
            match &event.kind {
                MagicEventKind::RandomOutcome(_) => panic!("one draw per placement"),
                MagicEventKind::ObjectCounterChanged {
                    kind,
                    before,
                    after,
                    ..
                } => {
                    assert_eq!((before.get(), after.get()), (0, 1));
                    placements.push(*kind);
                }
                _ => {}
            }
        }
        assert_eq!(placements, [selected]);
    }
}
