//! Stand a departed creature before binding its retained damage sources.
//!
//! A creature killed by deathtouch can retain its striker while the striker's
//! blocking relation retains that creature. Both incarnations must stand before
//! either is captured. The original damage sources are restored before retirement.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::borrow::Cow;

use crate::SemanticSnapshotIdentity;

pub(super) fn initial_row(row: &SemanticSnapshotIdentity) -> Cow<'_, SemanticSnapshotIdentity> {
    if !has_damage_sources(row) && !has_attachment_information(row) {
        return Cow::Borrowed(row);
    }
    let mut initial = row.clone();
    if let Some(permanent) = &mut initial.permanent {
        permanent.damage.deathtouch_sources.clear();
    }
    initial
        .designations
        .retain(|record| record.kind != crate::game::attachment_information::INFORMATION);
    Cow::Owned(initial)
}

pub(super) fn has_damage_sources(row: &SemanticSnapshotIdentity) -> bool {
    row.permanent
        .as_ref()
        .is_some_and(|permanent| !permanent.damage.deathtouch_sources.is_empty())
}

pub(super) fn has_attachment_information(row: &SemanticSnapshotIdentity) -> bool {
    row.designations
        .iter()
        .any(|record| record.kind == crate::game::attachment_information::INFORMATION)
}
