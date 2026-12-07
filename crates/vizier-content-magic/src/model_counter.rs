//! Typed counter identities and activation costs.

pub use vizier_rules::CounterKind;

#[cfg(test)]
mod tests {
    use super::CounterKind;

    #[test]
    fn counter_identity_vocabulary_has_unique_names_and_tags() {
        super::assert_counter_kind_runtime_tags();
        let mut names = std::collections::BTreeSet::new();
        for &kind in CounterKind::ALL {
            assert!(names.insert(kind.source_name()));
            assert_eq!(i64::from(kind.tag()), kind.runtime_tag());
            assert_eq!(
                kind.source_phrase(),
                format!("{} counter", kind.source_name())
            );
        }
        assert_eq!(CounterKind::Mire.tag(), 35);
        assert_eq!(
            CounterKind::from_runtime_tag(37),
            Some(CounterKind::Loyalty)
        );
        assert_eq!(CounterKind::Lore.tag(), 39);
        assert_eq!(CounterKind::Level.tag(), 40);
        assert_eq!(CounterKind::from_runtime_tag(40), Some(CounterKind::Level));
        for tag in [-1, 0, 256, 255, i64::MAX] {
            assert_eq!(CounterKind::from_runtime_tag(tag), None);
        }
    }

    #[test]
    fn merged_counter_tags_remain_distinct_and_round_trip() {
        let expected = [
            (CounterKind::Credit, 25),
            (CounterKind::Javelin, 26),
            (CounterKind::MinusTwoMinusTwo, 27),
            (CounterKind::PlusOnePlusTwo, 28),
            (CounterKind::Net, 29),
            (CounterKind::Tide, 30),
            (CounterKind::Cube, 31),
            (CounterKind::Carrion, 32),
            (CounterKind::Paralyzation, 33),
        ];
        for (kind, tag) in expected {
            assert_eq!(kind.runtime_tag(), tag);
            assert_eq!(CounterKind::from_runtime_tag(tag), Some(kind));
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceCounterCostDefinition {
    pub counter: CounterKind,
    pub count: u32,
}

#[cfg(test)]
pub(crate) fn assert_counter_kind_runtime_tags() {
    let kinds = CounterKind::ALL;
    let tags = kinds
        .iter()
        .map(|kind| kind.runtime_tag())
        .collect::<std::collections::BTreeSet<_>>();

    assert_eq!(tags.len(), kinds.len());
    for &kind in kinds {
        assert_eq!(
            CounterKind::from_runtime_tag(kind.runtime_tag()),
            Some(kind)
        );
    }

    assert_eq!(CounterKind::Spore.runtime_tag(), 22);
    assert_eq!(CounterKind::Credit.runtime_tag(), 25);
    assert_eq!(CounterKind::Javelin.runtime_tag(), 26);

    let choices = [
        CounterKind::PlusTwoPlusZero,
        CounterKind::PlusOnePlusOne,
        CounterKind::PlusZeroPlusTwo,
    ];
    let tag = CounterKind::runtime_choice_tag(&choices).expect("choice tag");
    assert!(CounterKind::from_runtime_tag(tag).is_none());
    assert_eq!(
        CounterKind::from_runtime_choice_tag(tag),
        Some(choices.to_vec())
    );
    assert!(CounterKind::runtime_choice_tag(&[choices[0], choices[0]]).is_none());
}
