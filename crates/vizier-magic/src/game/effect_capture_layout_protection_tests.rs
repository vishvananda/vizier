//! A color-mask grant discloses exactly one target and a valid five-color mask.
use super::*;
pub(super) fn assert_protection_layout() {
    let mut query = RuleQueryEffect {
        kind: crate::state::RuleQueryKind::Permission,
        query: crate::state::CAPTURED_COLOR_PROTECTION,
        predicate: None,
        priority: 0,
    };
    let target = TypedValue::<(), ()>::Object(());
    for mask in -1..=64 {
        assert_eq!(
            query_captures_match(&query, &[target.clone(), TypedValue::Integer(mask.into())]),
            (1..=31).contains(&mask)
        );
    }
    assert!(!query_captures_match(&query, std::slice::from_ref(&target)));
    assert!(!query_captures_match(
        &query,
        &[
            TypedValue::<(), ()>::Player(vizier_core::PlayerId(1)),
            TypedValue::Integer(1.into())
        ]
    ));
    query.priority = 1;
    assert!(query_layouts(&query).is_none());
    query.priority = 0;
    query.kind = crate::state::RuleQueryKind::Restriction;
    assert!(query_layouts(&query).is_none());
}
