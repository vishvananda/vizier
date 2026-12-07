//! The ordinary payment prefix must survive both recipient projections and roots.
pub(crate) fn mandatory_evidence_payments_agree_through_both_recipient_views() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/02-casting/collect-evidence-additional-exact", 0),
        (
            "foundation/02-casting/collect-evidence-additional-excess",
            0,
        ),
        (
            "foundation/02-casting/collect-evidence-additional-timing",
            0,
        ),
        (
            "foundation/02-casting/collect-evidence-additional-overshoot",
            0,
        ),
        (
            "foundation/02-casting/collect-evidence-additional-target-total",
            0,
        ),
        ("foundation/02-casting/collect-evidence-additional-zero", 0),
        ("sets/MKM/urgent-necropsy", 0),
    ]);
}

pub(crate) fn mandatory_evidence_refusals_agree_through_both_recipient_views() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        (
            "foundation/02-casting/collect-evidence-additional-insufficient",
            1,
        ),
        (
            "foundation/02-casting/collect-evidence-additional-foreign",
            1,
        ),
        (
            "foundation/02-casting/collect-evidence-additional-duplicate",
            1,
        ),
        ("foundation/02-casting/collect-evidence-additional-mana", 1),
        (
            "foundation/02-casting/collect-evidence-additional-target-short",
            1,
        ),
    ]);
}
