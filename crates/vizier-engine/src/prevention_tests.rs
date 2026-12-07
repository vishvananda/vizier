use super::{DamageAmount, Shield};
use vizier_core::CheckedI64;

#[test]
fn ordered_consumption_conserves_damage_and_unused_shield() {
    for budget in 0..=12 {
        for first in 0..=5 {
            for second in 0..=5 {
                let mut amounts = [CheckedI64::new(first), CheckedI64::new(second)];
                let mut shield = Shield::new(CheckedI64::new(budget));
                shield.apply(&mut amounts).unwrap();
                assert_eq!(amounts[0].get(), (first - budget).max(0));
                assert_eq!(amounts[1].get(), (second - (budget - first).max(0)).max(0));
                assert_eq!(shield.prevented().get(), budget.min(first + second));
                assert_eq!(shield.remaining().get(), (budget - first - second).max(0));
                assert_eq!(
                    amounts[0].get() + amounts[1].get() + shield.prevented().get(),
                    first + second
                );
            }
        }
    }
}

#[test]
fn one_pool_spans_assignment_boundaries_and_empty_groups() {
    let original = [3, 0, 2, 7].map(CheckedI64::new);
    for split in 0..=original.len() {
        let mut amounts = original;
        let mut shield = Shield::new(CheckedI64::new(8));
        let (first, second) = amounts.split_at_mut(split);
        shield.apply(first).unwrap();
        shield.apply(std::iter::empty::<&mut CheckedI64>()).unwrap();
        shield.apply(second).unwrap();
        assert_eq!(amounts.map(CheckedI64::get), [0, 0, 0, 4]);
        assert_eq!(shield.prevented().get(), 8);
        assert_eq!(shield.remaining().get(), 0);
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Recipient {
    id: u32,
    amount: CheckedI64,
    rider: bool,
}
impl DamageAmount for Recipient {
    fn amount(&self) -> CheckedI64 {
        self.amount
    }
    fn set_amount(&mut self, amount: CheckedI64) {
        self.amount = amount;
    }
}

#[test]
fn game_selected_recipients_keep_their_identity_and_riders() {
    let mut recipients = [
        Recipient {
            id: 4,
            amount: CheckedI64::new(3),
            rider: true,
        },
        Recipient {
            id: 9,
            amount: CheckedI64::new(7),
            rider: false,
        },
        Recipient {
            id: 2,
            amount: CheckedI64::new(5),
            rider: true,
        },
    ];
    let mut shield = Shield::new(CheckedI64::new(6));
    shield
        .apply(recipients.iter_mut().filter(|r| r.rider))
        .unwrap();
    assert_eq!(
        recipients,
        [
            Recipient {
                id: 4,
                amount: CheckedI64::ZERO,
                rider: true
            },
            Recipient {
                id: 9,
                amount: CheckedI64::new(7),
                rider: false
            },
            Recipient {
                id: 2,
                amount: CheckedI64::new(2),
                rider: true
            },
        ]
    );
    assert_eq!(shield.prevented().get(), 6);
}

#[test]
fn largest_admitted_quantities_do_not_require_a_total_damage_sum() {
    let mut amounts = [CheckedI64::new(i64::MAX); 2];
    let mut shield = Shield::new(CheckedI64::new(i64::MAX));
    shield.apply(&mut amounts).unwrap();
    assert_eq!(amounts.map(CheckedI64::get), [0, i64::MAX]);
    assert_eq!(shield.prevented().get(), i64::MAX);
    assert_eq!(shield.remaining().get(), 0);
}

#[test]
fn affected_group_selection_uses_supplied_player_order_and_skips_unowned_groups() {
    let groups = std::collections::BTreeMap::from([
        (1, (0, true)),
        (2, (1, true)),
        (3, (2, false)),
        (4, (2, true)),
        (5, (2, true)),
    ]);
    let selected = super::first_affected(
        &[2, 1],
        &groups,
        |(_, ambiguous)| *ambiguous,
        |_, (owner, _)| Some(*owner),
        |id, _| u64::from(*id != 5),
    );
    assert_eq!(selected.map(|(id, _)| *id), Some(5));
    assert!(
        super::first_affected(
            &[3],
            &groups,
            |(_, ambiguous)| *ambiguous,
            |_, (owner, _)| Some(*owner),
            |_, _| 0,
        )
        .is_none()
    );
}
