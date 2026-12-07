use super::GrantedKeyword;

pub(crate) fn phasing_tag_is_stable_and_distinct() {
    assert_eq!(GrantedKeyword::Phasing.oracle_name(), "Phasing");
    assert_eq!(GrantedKeyword::Phasing.runtime_tag(), 28);
    assert_eq!(
        GrantedKeyword::from_runtime_tag(28),
        Some(GrantedKeyword::Phasing)
    );
    for tag in 1..28 {
        assert_ne!(
            GrantedKeyword::from_runtime_tag(tag),
            Some(GrantedKeyword::Phasing)
        );
    }
    assert_eq!(GrantedKeyword::from_runtime_tag(38), None);
}
