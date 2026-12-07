use vizier_engine::region_inspection::{InspectionAccess, InspectionError};
use vizier_engine::region_inspection_many::choose_many_and_bury;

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

fn several_choices_bury_only_the_remainder_and_preserve_uninspected_order() {
    let mut region = Region {
        items: vec![1, 2, 3, 4, 5, 6, 7],
        randomizations: 0,
    };
    let plan = choose_many_and_bury(&mut region, 5, 2, &[4, 7]).unwrap();
    assert_eq!(plan.selected, [4, 7]);
    assert_eq!(plan.inspected, [3, 4, 5, 6, 7]);
    assert_eq!(plan.remaining, [6, 5, 3, 1, 2]);
    assert_eq!(region.randomizations, 1);
    assert_eq!(region.items, [1, 2, 3, 4, 5, 6, 7]);
}

fn missing_duplicate_and_outside_choices_refuse_before_randomization() {
    for selected in [
        vec![],
        vec![4],
        vec![4, 4],
        vec![1, 4],
        vec![4, 9],
        vec![3, 4, 5],
    ] {
        let mut region = Region {
            items: vec![1, 2, 3, 4, 5],
            randomizations: 0,
        };
        assert_eq!(
            choose_many_and_bury(&mut region, 3, 2, &selected),
            Err(InspectionError::InvalidSelection)
        );
        assert_eq!(region.randomizations, 0);
    }
}

fn short_empty_and_zero_windows_select_only_available_items() {
    for (items, count, take, selected, remaining) in [
        (vec![], 5, 2, vec![], vec![]),
        (vec![1], 5, 2, vec![1], vec![]),
        (vec![1, 2], 5, 2, vec![2, 1], vec![]),
        (vec![1, 2], 0, 2, vec![], vec![1, 2]),
        (vec![1, 2], 1, 0, vec![], vec![2, 1]),
    ] {
        let mut region = Region {
            items,
            randomizations: 0,
        };
        let plan = choose_many_and_bury(&mut region, count, take, &selected).unwrap();
        assert_eq!(plan.remaining, remaining);
        assert_eq!(region.randomizations, 0);
    }
}

pub(crate) fn assert_many_inspection_contract() {
    crate::region_reorder::contract();
    several_choices_bury_only_the_remainder_and_preserve_uninspected_order();
    missing_duplicate_and_outside_choices_refuse_before_randomization();
    short_empty_and_zero_windows_select_only_available_items();
}
