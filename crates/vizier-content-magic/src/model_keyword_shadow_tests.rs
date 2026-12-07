use super::GrantedKeyword;

pub(crate) fn shadow_has_a_distinct_stable_keyword_tag() {
    assert_eq!(GrantedKeyword::Shadow.oracle_name(), "Shadow");
    assert_eq!(GrantedKeyword::Shadow.runtime_tag(), 25);
    assert_eq!(
        GrantedKeyword::from_runtime_tag(25),
        Some(GrantedKeyword::Shadow)
    );
    for tag in 1..25 {
        let keyword = GrantedKeyword::from_runtime_tag(tag).expect("existing keyword");
        assert_ne!(keyword, GrantedKeyword::Shadow);
        assert_eq!(keyword.runtime_tag(), tag);
    }
}
