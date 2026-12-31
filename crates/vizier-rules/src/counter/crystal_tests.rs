use super::CounterKind;

pub(crate) fn crystal_identity_preserves_existing_tags_and_counter_choices() {
    super::ore_tests::ore_counter_has_a_new_stable_tag_and_source_phrase();
    super::aura_tests::aura_counter_kinds_keep_stable_source_and_runtime_tags();
    assert_eq!(CounterKind::Crystal.tag(), 51);
    assert_eq!(CounterKind::Crystal.source_phrase(), "crystal counter");
    assert_eq!(CounterKind::Crystal.source_article(), "a ");
    let mut tags = std::collections::BTreeSet::new();
    for &kind in CounterKind::ALL {
        assert!(tags.insert(kind.tag()));
        assert_eq!(
            CounterKind::from_runtime_tag(kind.runtime_tag()),
            Some(kind)
        );
    }
    assert_eq!(CounterKind::Charge.tag(), 13);
    assert_eq!(CounterKind::Oil.tag(), 49);
    assert_eq!(CounterKind::from_runtime_tag(55), Some(CounterKind::Page));
    assert_eq!(CounterKind::Page.source_phrase(), "page counter");
    assert_eq!(CounterKind::Page.source_article(), "a ");
    assert_eq!(CounterKind::from_runtime_tag(56), Some(CounterKind::Plague));
    for (tag, kind) in [
        (57, CounterKind::Flying),
        (58, CounterKind::FirstStrike),
        (59, CounterKind::Deathtouch),
        (60, CounterKind::Hexproof),
        (61, CounterKind::Menace),
        (62, CounterKind::Vigilance),
        (63, CounterKind::Indestructible),
    ] {
        assert_eq!(CounterKind::from_runtime_tag(tag), Some(kind));
    }
    assert_eq!(CounterKind::from_runtime_tag(64), Some(CounterKind::Aim));
    assert_eq!(CounterKind::from_runtime_tag(220), Some(CounterKind::Wreck));
    assert_eq!(
        CounterKind::from_runtime_tag(221),
        Some(CounterKind::Training)
    );
    assert_eq!(CounterKind::from_runtime_tag(222), Some(CounterKind::Acorn));
    assert_eq!(CounterKind::from_runtime_tag(232), Some(CounterKind::Rad));
    assert_eq!(CounterKind::from_runtime_tag(233), Some(CounterKind::Aegis));
    assert_eq!(
        CounterKind::from_runtime_tag(249),
        Some(CounterKind::Voyage)
    );
    assert_eq!(
        CounterKind::from_runtime_tag(250),
        Some(CounterKind::Defense)
    );
    assert_eq!(CounterKind::from_runtime_tag(251), Some(CounterKind::Hone));
    assert_eq!(
        CounterKind::from_runtime_tag(252),
        Some(CounterKind::MinusTwoMinusOne)
    );
    assert_eq!(
        CounterKind::from_runtime_tag(253),
        Some(CounterKind::Exalted)
    );
    assert_eq!(CounterKind::Exalted.source_article(), "an ");
    assert_eq!(CounterKind::Exalted.source_phrase(), "exalted counter");
    assert_eq!(CounterKind::from_runtime_tag(254), None);
    assert_eq!(CounterKind::from_runtime_tag(255), None);
    let choices = [CounterKind::Crystal, CounterKind::Charge];
    let tag = CounterKind::runtime_choice_tag(&choices).unwrap();
    assert_eq!(
        CounterKind::from_runtime_choice_tag(tag),
        Some(choices.to_vec())
    );
}
