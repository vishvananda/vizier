//! Contract for selecting from an inspected window without disturbing its tail.
use vizier_engine::region_inspection::{InspectionAccess, InspectionError, choose_and_bury};

struct Region {
    items: Vec<u8>,
    randomizations: usize,
}

impl InspectionAccess for Region {
    type Item = u8;
    type Error = ();

    fn ordered_items(&self) -> &[u8] {
        &self.items
    }

    fn random_order(&mut self, items: &mut [u8]) -> Result<(), ()> {
        self.randomizations += 1;
        items.reverse();
        Ok(())
    }
}

fn inspected_partition_preserves_uninspected_order_and_buries_only_the_remainder() {
    let mut region = Region {
        items: vec![1, 2, 3, 4, 5, 6],
        randomizations: 0,
    };
    let plan = choose_and_bury(&mut region, 4, Some(5)).expect("valid choice");
    assert_eq!(plan.inspected, [3, 4, 5, 6]);
    assert_eq!(plan.selected, Some(5));
    assert_eq!(plan.remaining, [6, 4, 3, 1, 2]);
    assert_eq!(region.randomizations, 1);
    assert_eq!(region.items, [1, 2, 3, 4, 5, 6]);
}

fn inspected_partition_handles_empty_short_and_zero_windows() {
    for (items, count, selected, expected) in [
        (vec![], 4, None, vec![]),
        (vec![1], 4, Some(1), vec![]),
        (vec![1, 2], 4, Some(1), vec![2]),
        (vec![1, 2], 0, None, vec![1, 2]),
    ] {
        let mut region = Region {
            items,
            randomizations: 0,
        };
        assert_eq!(
            choose_and_bury(&mut region, count, selected)
                .expect("bounded window")
                .remaining,
            expected
        );
        assert_eq!(region.randomizations, 0);
    }
}

fn inspected_partition_refuses_near_misses_before_randomizing() {
    for (count, selected) in [(2, Some(1)), (2, None), (0, Some(3))] {
        let mut region = Region {
            items: vec![1, 2, 3],
            randomizations: 0,
        };
        assert_eq!(
            choose_and_bury(&mut region, count, selected),
            Err(InspectionError::InvalidSelection)
        );
        assert_eq!(region.randomizations, 0);
    }
}

pub(crate) fn assert_inspection_contract() {
    crate::region_inspection_many::assert_many_inspection_contract();
    crate::region_top::assert_top_window_contract();
    inspected_partition_preserves_uninspected_order_and_buries_only_the_remainder();
    inspected_partition_handles_empty_short_and_zero_windows();
    inspected_partition_refuses_near_misses_before_randomizing();
}
