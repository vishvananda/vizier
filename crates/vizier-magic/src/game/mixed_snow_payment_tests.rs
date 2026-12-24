use crate::game::mana::{
    ManaSpendKind, ManaSpendPermissions, UnlimitedMana, remaining_requirements, spend_mana,
};
use crate::state::{Color, ManaExpiry, ManaKind, ManaRequirement, ManaUnit, ObjectReference};
use vizier_core::{EventSeq, ObjectId};

fn unit(kind: ManaKind, snow: bool, amount: i64, index: u32) -> ManaUnit {
    ManaUnit {
        kind,
        snow,
        amount: amount.into(),
        source: ObjectReference::Live(ObjectId::from_parts(index, 1)),
        produced_by: EventSeq(u64::from(index) + 1),
        restrictions: vec![],
        riders: vec![],
        cast_only: None,
        expires: ManaExpiry::Step,
    }
}

fn exhaustive(pool: &mut [(ManaKind, bool, i64)], cost: &[ManaRequirement]) -> bool {
    let Some((first, rest)) = cost.split_first() else {
        return true;
    };
    let (amount, accepts): (i64, fn(ManaKind, bool) -> bool) = match first {
        ManaRequirement::Snow(n) => (n.get(), |_, snow| snow),
        ManaRequirement::Colored(Color::Black, n) => (n.get(), |kind, _| kind == ManaKind::Black),
        ManaRequirement::Colorless(n) => (n.get(), |kind, _| kind == ManaKind::Colorless),
        ManaRequirement::Generic(n) => (n.get(), |_, _| true),
        ManaRequirement::Hybrid(..) => unreachable!("hybrid costs use dedicated payment tests"),
        ManaRequirement::Colored(..) => unreachable!(),
    };
    if amount == 0 {
        return exhaustive(pool, rest);
    }
    let mut reduced = cost.to_vec();
    reduced[0] = match first {
        ManaRequirement::Snow(_) => ManaRequirement::Snow((amount - 1).into()),
        ManaRequirement::Colored(color, _) => ManaRequirement::Colored(*color, (amount - 1).into()),
        ManaRequirement::Colorless(_) => ManaRequirement::Colorless((amount - 1).into()),
        ManaRequirement::Generic(_) => ManaRequirement::Generic((amount - 1).into()),
        ManaRequirement::Hybrid(..) => unreachable!("hybrid costs use dedicated payment tests"),
    };
    for index in 0..pool.len() {
        if pool[index].2 == 0 || !accepts(pool[index].0, pool[index].1) {
            continue;
        }
        pool[index].2 -= 1;
        let success = exhaustive(pool, &reduced);
        pool[index].2 += 1;
        if success {
            return true;
        }
    }
    false
}

#[test]
fn allocation_matches_bounded_exhaustive_oracle() {
    let variants = [
        (ManaKind::Black, true),
        (ManaKind::Black, false),
        (ManaKind::Green, true),
        (ManaKind::Colorless, false),
    ];
    let costs = [
        ManaRequirement::Snow(1.into()),
        ManaRequirement::Colored(Color::Black, 1.into()),
        ManaRequirement::Generic(1.into()),
        ManaRequirement::Colorless(1.into()),
    ];
    let permissions = ManaSpendPermissions::default();
    let mut checked = 0;
    for a in 0..variants.len() {
        for b in 0..variants.len() {
            for amount_a in 0..=2 {
                for amount_b in 0..=2 {
                    let pool = [
                        unit(variants[a].0, variants[a].1, amount_a, 0),
                        unit(variants[b].0, variants[b].1, amount_b, 1),
                    ];
                    for first in costs {
                        for second in costs {
                            for third in costs {
                                let requirements = [first, second, third];
                                let expected = exhaustive(
                                    &mut [
                                        (variants[a].0, variants[a].1, amount_a),
                                        (variants[b].0, variants[b].1, amount_b),
                                    ],
                                    &requirements,
                                );
                                let actual = spend_mana(
                                    &pool,
                                    &requirements,
                                    &ManaSpendKind::Other,
                                    &permissions,
                                    crate::game::mana::UnlimitedMana::default(),
                                );
                                assert_eq!(actual.is_some(), expected, "{pool:?} {requirements:?}");
                                assert_eq!(
                                    remaining_requirements(
                                        &pool,
                                        &requirements,
                                        &ManaSpendKind::Other,
                                        &permissions,
                                        UnlimitedMana::default()
                                    )
                                    .is_empty(),
                                    expected
                                );
                                if let Some(payment) = actual {
                                    assert_eq!(
                                        payment
                                            .record
                                            .payments
                                            .iter()
                                            .map(|p| p.amount.get())
                                            .sum::<i64>(),
                                        3
                                    );
                                }
                                checked += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(checked, 9216);
}

#[test]
fn permissions_restrictions_and_deficits_preserve_provenance() {
    payment_records_preserve_cost_and_match_rank_order();
    constrained_requirements_keep_source_order();
    let cost = [ManaRequirement::Snow(1.into())];
    let mut permissions = ManaSpendPermissions::default();
    permissions.require_actual_kind(0, ManaKind::Black);
    permissions.allow(ManaKind::Green, ManaKind::Black);
    for pool in [
        [unit(ManaKind::Black, false, 1, 0)],
        [unit(ManaKind::Green, true, 1, 0)],
    ] {
        for unlimited in [
            UnlimitedMana::default(),
            UnlimitedMana {
                every_kind: true,
                ..UnlimitedMana::default()
            },
        ] {
            assert!(
                spend_mana(&pool, &cost, &ManaSpendKind::Other, &permissions, unlimited).is_none()
            );
            assert_eq!(
                remaining_requirements(
                    &pool,
                    &cost,
                    &ManaSpendKind::Other,
                    &permissions,
                    unlimited
                ),
                cost
            );
        }
    }
    let unlimited = spend_mana(
        &[],
        &[
            ManaRequirement::Colored(Color::Black, 2.into()),
            ManaRequirement::Generic(3.into()),
        ],
        &ManaSpendKind::Other,
        &ManaSpendPermissions::default(),
        UnlimitedMana {
            every_kind: true,
            ..UnlimitedMana::default()
        },
    )
    .unwrap();
    assert!(unlimited.remaining.is_empty());
    assert_eq!(
        unlimited
            .record
            .payments
            .iter()
            .map(|payment| payment.amount.get())
            .sum::<i64>(),
        5
    );
    assert!(
        unlimited.record.payments.iter().all(|payment| !payment.snow
            && matches!(payment.source, crate::state::RulesSource::Format(_)))
    );
    let card_type = vizier_content_magic::CardTypeId::from_index(1);
    let mut mana = unit(ManaKind::Black, true, 1_000_000_000, 3);
    mana.restrictions
        .push(crate::state::ManaRestrictionId::cast_spell_with_card_type(card_type).unwrap());
    mana.riders.push(crate::state::ManaRiderId(1));
    let costs = [
        ManaRequirement::Snow(500_000_000.into()),
        ManaRequirement::Colored(Color::Black, 500_000_000.into()),
    ];
    assert!(
        spend_mana(
            &[mana.clone()],
            &costs,
            &ManaSpendKind::Other,
            &permissions,
            UnlimitedMana::default()
        )
        .is_none()
    );
    let payment = spend_mana(
        &[mana.clone()],
        &costs,
        &ManaSpendKind::Spell(vec![card_type].into()),
        &permissions,
        crate::game::mana::UnlimitedMana::default(),
    )
    .unwrap();
    assert_eq!(payment.record.payments.len(), 2);
    for (index, entry) in payment.record.payments.iter().enumerate() {
        assert_eq!(entry.requirement.0 as usize, index);
        assert_eq!(
            entry.source,
            crate::state::RulesSource::Object(mana.source.clone())
        );
        assert_eq!(entry.produced_by, mana.produced_by);
        assert_eq!(entry.riders, mana.riders);
        assert_eq!(entry.restrictions, mana.restrictions);
        assert!(entry.snow);
    }
    assert!(payment.remaining.is_empty());
    assert!(
        spend_mana(
            &[],
            &[ManaRequirement::Generic(0.into())],
            &ManaSpendKind::Other,
            &permissions,
            UnlimitedMana {
                every_kind: true,
                ..UnlimitedMana::default()
            }
        )
        .unwrap()
        .record
        .payments
        .is_empty()
    );
}

#[test]
fn manual_and_automatic_payment_reassign_mixed_pools() {
    use super::snow_mana::{A, Witness};
    use crate::game::MagicOutcome;
    for name in ["Black Snow Spell", "Snow Black Spell"] {
        for other in ["Ordinary Well", "Snow-Covered Forest"] {
            for reverse in [false, true] {
                for manual in [false, true] {
                    let mut w = Witness::new();
                    let black = w.permanent("Snow Well");
                    let second = w.permanent(other);
                    if manual {
                        for source in if reverse {
                            [second, black]
                        } else {
                            [black, second]
                        } {
                            w.mana(source);
                        }
                    }
                    assert!(matches!(w.cast(name), MagicOutcome::Committed(_)));
                    w.resolve();
                    assert!(w.engine.player(A).unwrap().mana.is_empty());
                    w.replay();
                }
            }
        }
    }
}

// Event order is part of the frozen non-snow contract, even when the final
// pool and paid amounts would be identical under another ordering.
fn payment_records_preserve_cost_and_match_rank_order() {
    let costs = [
        ManaRequirement::Generic(1.into()),
        ManaRequirement::Colored(Color::Black, 2.into()),
    ];
    let pool = [
        unit(ManaKind::Green, false, 1, 0),
        unit(ManaKind::Black, false, 1, 1),
        unit(ManaKind::Colorless, false, 1, 2),
    ];
    let mut permissions = ManaSpendPermissions::default();
    permissions.allow(ManaKind::Green, ManaKind::Black);
    let payment = spend_mana(
        &pool,
        &costs,
        &ManaSpendKind::Other,
        &permissions,
        UnlimitedMana::default(),
    )
    .unwrap();
    assert!(payment.remaining.is_empty());
    assert_eq!(
        payment
            .record
            .payments
            .iter()
            .map(|p| (
                p.requirement.0,
                p.produced_by,
                p.kind,
                p.amount.get(),
                p.snow
            ))
            .collect::<Vec<_>>(),
        vec![
            (1, EventSeq(2), ManaKind::Black, 1, false),
            (1, EventSeq(1), ManaKind::Green, 1, false),
            (0, EventSeq(3), ManaKind::Colorless, 1, false),
        ]
    );
    let unlimited = spend_mana(
        &[],
        &costs,
        &ManaSpendKind::Other,
        &permissions,
        UnlimitedMana {
            every_kind: true,
            ..UnlimitedMana::default()
        },
    )
    .unwrap();
    assert_eq!(
        unlimited
            .record
            .payments
            .iter()
            .map(|p| p.requirement.0)
            .collect::<Vec<_>>(),
        vec![1, 0]
    );
    permissions.require_actual_kind(0, ManaKind::Colorless);
    let constrained = spend_mana(
        &pool,
        &costs,
        &ManaSpendKind::Other,
        &permissions,
        UnlimitedMana::default(),
    )
    .unwrap();
    assert_eq!(
        constrained
            .record
            .payments
            .iter()
            .map(|p| p.requirement.0)
            .collect::<Vec<_>>(),
        vec![0, 1, 1]
    );
}

fn constrained_requirements_keep_source_order() {
    let pool = [unit(ManaKind::Black, false, 2, 0)];
    let costs = [
        ManaRequirement::Generic(1.into()),
        ManaRequirement::Colored(Color::Black, 1.into()),
    ];
    let mut permissions = ManaSpendPermissions::default();
    permissions.require_actual_kind(0, ManaKind::Black);
    permissions.require_actual_kind(1, ManaKind::Black);
    let payment = spend_mana(
        &pool,
        &costs,
        &ManaSpendKind::Other,
        &permissions,
        UnlimitedMana::default(),
    )
    .unwrap();
    assert_eq!(
        payment
            .record
            .payments
            .iter()
            .map(|p| p.requirement.0)
            .collect::<Vec<_>>(),
        vec![0, 1]
    );
}
