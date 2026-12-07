use super::GrantedKeyword;

pub(crate) fn hexproof_has_a_stable_distinct_keyword_tag() {
    super::keyword_hexproof_from::tests::qualities_match_colors_and_keep_distinct_stable_keyword_tags();
    assert_eq!(GrantedKeyword::Hexproof.oracle_name(), "Hexproof");
    assert_eq!(GrantedKeyword::Hexproof.runtime_tag(), 22);
    assert_eq!(
        GrantedKeyword::from_runtime_tag(22),
        Some(GrantedKeyword::Hexproof)
    );
    assert_ne!(
        GrantedKeyword::Hexproof.runtime_tag(),
        GrantedKeyword::Shroud.runtime_tag()
    );
}

#[test]
fn changeling_tag_is_distinct_from_existing_keywords() {
    crate::creature_subtypes::tests::changeling_unions_creature_types_preserves_other_types_and_is_idempotent();
    assert_eq!(GrantedKeyword::Changeling.runtime_tag(), 23);
    assert_eq!(
        GrantedKeyword::from_runtime_tag(23),
        Some(GrantedKeyword::Changeling)
    );
    assert_eq!(
        GrantedKeyword::from_runtime_tag(22),
        Some(GrantedKeyword::Hexproof)
    );
}
