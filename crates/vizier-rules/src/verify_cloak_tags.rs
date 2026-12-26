//! Cloak has one typed action; its procedure axis is an operand.
use crate::{ActionKind, CloakProcedure};
pub(super) fn assert_stable_tags() {
    assert_eq!(ActionKind::Cloak.tag(), 240);
    assert_eq!(ActionKind::from_tag(240), Some(ActionKind::Cloak));
    for retired in 238..240 {
        assert_eq!(ActionKind::from_tag(retired), None);
    }
    for (kind, tag) in [
        (CloakProcedure::Cards, 1),
        (CloakProcedure::Hand, 2),
        (CloakProcedure::InspectedLibraryTop, 3),
        (CloakProcedure::TargetAndLibrary, 4),
        (CloakProcedure::DisguiseSubset, 5),
        (CloakProcedure::ManifestPile, 6),
    ] {
        assert_eq!(kind.tag(), tag);
        assert_eq!(CloakProcedure::from_tag(tag), Some(kind));
    }
    assert_eq!(CloakProcedure::from_tag(0), None);
    assert_eq!(CloakProcedure::from_tag(7), None);
}
