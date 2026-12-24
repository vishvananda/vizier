//! Payment units are generic assistance, scoped and bounded by the printed cost.
use super::{WATERBEND_ORDINAL, unit};
use crate::game::ManaAbilityActivation;
use crate::game::mana::{ManaSpendKind, ManaSpendPermissions, UnlimitedMana, spend_mana};
use crate::state::ManaRequirement;
use vizier_core::ObjectId;

pub(in crate::game) fn helpers_only_pay_generic_within_the_waterbend_component() {
    let helpers = [1_u32, 2, 3].map(|slot| {
        unit(ManaAbilityActivation {
            source: ObjectId::from_parts(slot, 1),
            ability_ordinal: WATERBEND_ORDINAL,
            mana_kind: None,
            sacrifice: None,
            counters_removed: None,
        })
    });
    let mut permissions = ManaSpendPermissions::default();
    permissions.waterbend_maximum = 2;
    let kind = ManaSpendKind::ActivatedAbility(Vec::new().into());
    let spend = |requirements: &[ManaRequirement], permissions: &ManaSpendPermissions| {
        spend_mana(
            &helpers,
            requirements,
            &kind,
            permissions,
            UnlimitedMana::default(),
        )
    };
    assert!(spend(&[ManaRequirement::Generic(2_i64.into())], &permissions).is_some());
    assert!(
        spend(&[ManaRequirement::Generic(3_i64.into())], &permissions).is_none(),
        "an extra generic tax cannot expand the component"
    );
    assert!(
        spend(
            &[ManaRequirement::Colored(
                crate::state::Color::Blue,
                1_i64.into()
            )],
            &permissions
        )
        .is_none()
    );
    assert!(spend(&[ManaRequirement::Colorless(1_i64.into())], &permissions).is_none());
    assert!(spend(&[ManaRequirement::Snow(1_i64.into())], &permissions).is_none());
    assert!(
        spend(
            &[ManaRequirement::Generic(1_i64.into())],
            &ManaSpendPermissions::default()
        )
        .is_none(),
        "ordinary payments cannot use assistance"
    );
}

#[test]
fn waterbend_assistance_cannot_be_used_as_delve_or_retained_mana() {
    super::cast_tests::casting_helpers_pay_only_the_additional_component();
    super::cast_tests::casting_helpers_commit_with_recipient_roots_checkpoint_and_replay();
    super::view_tests::waterbend_cast_view_roundtrips_and_issued_payment_completes();
    let source = ObjectId::from_parts(1, 1);
    let waterbend = ManaAbilityActivation {
        source,
        ability_ordinal: WATERBEND_ORDINAL,
        mana_kind: None,
        sacrifice: None,
        counters_removed: None,
    };
    assert!(super::is_waterbend(waterbend));
    assert!(!super::super::delve::is_delve(waterbend));
    assert!(!super::super::convoke::is_convoke(waterbend));
    let helper = unit(waterbend);
    assert!(!super::super::delve::is_delve_unit(&helper));
    assert!(!super::super::convoke::is_convoke_unit(&helper));
    let mut permissions = ManaSpendPermissions::default();
    permissions.waterbend_maximum = 1;
    let mut payment = spend_mana(
        &[helper],
        &[ManaRequirement::Generic(0_i64.into())],
        &ManaSpendKind::ActivatedAbility(Vec::new().into()),
        &permissions,
        UnlimitedMana::default(),
    )
    .unwrap();
    super::finalize(&mut payment, vizier_core::EventSeq(1));
    assert!(
        payment.remaining.is_empty(),
        "unused assistance must never remain as mana"
    );
    assert!(
        spend_mana(
            &payment.remaining,
            &[ManaRequirement::Generic(1_i64.into())],
            &ManaSpendKind::Spell(Vec::new().into()),
            &ManaSpendPermissions::default(),
            UnlimitedMana::default(),
        )
        .is_none()
    );
}
