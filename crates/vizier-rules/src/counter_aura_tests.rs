use super::CounterKind;

pub(crate) fn aura_counter_kinds_keep_stable_source_and_runtime_tags() {
    for (kind, tag, name) in [
        (CounterKind::Fuse, 53, "fuse"),
        (CounterKind::Infection, 54, "infection"),
    ] {
        assert_eq!(kind.tag(), tag);
        assert_eq!(kind.runtime_tag(), i64::from(tag));
        assert_eq!(kind.source_name(), name);
        assert_eq!(kind.source_phrase(), format!("{name} counter"));
        assert_eq!(CounterKind::from_runtime_tag(i64::from(tag)), Some(kind));
    }
}
