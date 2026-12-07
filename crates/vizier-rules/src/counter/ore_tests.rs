use super::CounterKind;

pub(crate) fn ore_counter_has_a_new_stable_tag_and_source_phrase() {
    assert_eq!(CounterKind::Ore.source_name(), "ore");
    assert_eq!(CounterKind::Ore.source_phrase(), "ore counter");
    assert_eq!(CounterKind::Ore.tag(), 52);
    assert_eq!(CounterKind::Ore.runtime_tag(), 52);
    assert_eq!(CounterKind::from_runtime_tag(52), Some(CounterKind::Ore));
}
