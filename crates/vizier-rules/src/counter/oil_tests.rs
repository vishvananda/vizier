use super::CounterKind;

pub(crate) fn oil_has_a_distinct_stable_tag_and_source_article() {
    assert_eq!(CounterKind::Oil.tag(), 49);
    assert_eq!(CounterKind::Oil.runtime_tag(), 49);
    assert_eq!(CounterKind::from_runtime_tag(49), Some(CounterKind::Oil));
    assert_eq!(CounterKind::from_runtime_tag(50), Some(CounterKind::Arrow));
    assert_eq!(
        CounterKind::from_runtime_tag(51),
        Some(CounterKind::Crystal)
    );
    assert_eq!(CounterKind::Oil.source_name(), "oil");
    assert_eq!(CounterKind::Oil.source_phrase(), "oil counter");
    assert_eq!(CounterKind::Oil.source_article(), "an ");
    let kinds = [CounterKind::Oil, CounterKind::Ki, CounterKind::Charge];
    let tag = CounterKind::runtime_choice_tag(&kinds).unwrap();
    assert_eq!(
        CounterKind::from_runtime_choice_tag(tag),
        Some(kinds.to_vec())
    );
    assert_eq!(CounterKind::Ki.tag(), 47);
}
