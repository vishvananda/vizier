pub use vizier_magic_state::counter_kind::*;

#[cfg(test)]
mod tests {
    use super::{CUBE_COUNTER, MINUS_ZERO_MINUS_TWO_COUNTER, PIN_COUNTER, TIDE_COUNTER};

    #[test]
    fn counter_identity_does_not_alias_registered_kinds() {
        crate::game::counter_replacement::tests::stun_uses_pending_counter_totals_and_never_replaces_a_tap_or_noop(
        );
        crate::game::source_counter::keyword_tests::keyword_counters_derive_and_remove_only_their_named_ability();
        let mut ids = std::collections::BTreeSet::new();
        for &kind in vizier_content_magic::CounterKind::ALL {
            assert!(
                ids.insert(crate::game::source_counter::kind_id(kind)),
                "{kind:?} aliases another counter"
            );
        }
    }

    #[test]
    fn counter_identity_keeps_storage_out_of_toughness_and_costs() {
        use crate::game::{source_counter, test_support};
        use crate::state::{ObjectReference, RuleTag, RulesSource};
        use vizier_content_magic::{CounterKind, SourceCounterCostDefinition};
        use vizier_core::{CheckedI64, MatchId, PlayerId};
        crate::game::source_counter::sequence_tests::repeated_counter_changes_preserve_events_and_replay();
        let (mut engine, _, mut driver, first, _) = test_support::setup_battlefield(
            MatchId([96; 16]),
            test_support::CARDS,
            &[test_support::BEARS],
            &[],
        );
        let bear = first[0];
        for (kind, amount) in [
            (CounterKind::Storage, 3),
            (CounterKind::Mire, 2),
            (CounterKind::MinusZeroMinusOne, 1),
        ] {
            let mut events = Vec::new();
            source_counter::change(
                &engine,
                &ObjectReference::Live(bear),
                kind.runtime_tag(),
                amount,
                &mut events,
            )
            .unwrap();
            let outcome = engine.commit(
                driver.meta(&engine, PlayerId(1)),
                RulesSource::Rule(RuleTag(997)),
                events,
            );
            assert!(
                matches!(outcome, crate::MagicOutcome::Committed(_)),
                "{outcome:?}"
            );
            driver.next_command += 1;
            let characteristics = engine
                .current_characteristics(bear)
                .expect("storage counters must not kill the creature");
            let expected = if kind == CounterKind::MinusZeroMinusOne {
                1
            } else {
                2
            };
            assert_eq!(characteristics.toughness, Some(CheckedI64::new(expected)));
        }
        assert_eq!(
            engine.current_characteristics(bear).unwrap().toughness,
            Some(CheckedI64::new(1))
        );
        let mut events = Vec::new();
        source_counter::pay_cost(
            &engine,
            bear,
            SourceCounterCostDefinition {
                counter: CounterKind::Storage,
                count: 2,
            },
            &mut events,
        )
        .unwrap();
        let outcome = engine.commit(
            driver.meta(&engine, PlayerId(1)),
            RulesSource::Rule(RuleTag(997)),
            events,
        );
        assert!(
            matches!(outcome, crate::MagicOutcome::Committed(_)),
            "{outcome:?}"
        );
        assert_eq!(
            engine.current_characteristics(bear).unwrap().toughness,
            Some(CheckedI64::new(1))
        );
        for kind in [CounterKind::Storage, CounterKind::MinusZeroMinusOne] {
            assert_eq!(
                engine
                    .state
                    .objects()
                    .get(bear)
                    .unwrap()
                    .counters
                    .get(&source_counter::kind_id(kind)),
                Some(&CheckedI64::new(1))
            );
        }
        assert_eq!(
            engine
                .state
                .objects()
                .get(bear)
                .unwrap()
                .counters
                .get(&super::MIRE_COUNTER),
            Some(&CheckedI64::new(2))
        );
    }

    #[test]
    fn merged_counter_ids_remain_distinct() {
        assert_ne!(CUBE_COUNTER, TIDE_COUNTER);
        assert_ne!(CUBE_COUNTER, MINUS_ZERO_MINUS_TWO_COUNTER);
        assert_eq!(CUBE_COUNTER.0, 31);
        assert_eq!(MINUS_ZERO_MINUS_TWO_COUNTER.0, 34);
        assert_eq!(PIN_COUNTER.0, 36);
    }
}
