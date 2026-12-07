use super::GrantedKeyword;

pub(crate) fn double_strike_has_a_stable_distinct_typed_keyword_tag() {
    let keyword = GrantedKeyword::DoubleStrike;
    assert_eq!(keyword.oracle_name(), "Double strike");
    assert_eq!(keyword.runtime_tag(), 21);
    assert_eq!(GrantedKeyword::from_runtime_tag(21), Some(keyword));
    assert_ne!(
        keyword.runtime_tag(),
        GrantedKeyword::FirstStrike.runtime_tag()
    );
}
