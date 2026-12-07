use super::{GroupRef, Rules, filter};
use crate::{
    ids::{TargetOccurrenceId, TargetSpecId},
    target::TargetGroup,
};
use std::cell::RefCell;

#[derive(Default)]
struct Policy {
    calls: RefCell<Vec<(u32, u8)>>,
}
impl Rules<u8> for Policy {
    type Context = u32;
    type Error = &'static str;
    fn bind(&self, group: &GroupRef<'_, u8>) -> Result<u32, &'static str> {
        self.calls.borrow_mut().push((group.restriction.0, 0));
        (group.restriction.0 != 0)
            .then_some(group.restriction.0)
            .ok_or("binding")
    }
    fn legal(&self, context: &u32, target: &u8) -> Result<bool, &'static str> {
        self.calls.borrow_mut().push((*context, *target));
        if *target == 99 {
            Err("query")
        } else {
            Ok(u32::from(*target) % 2 == *context % 2)
        }
    }
}
fn group(occurrence: u64, restriction: u32, targets: Vec<u8>) -> TargetGroup<u8> {
    TargetGroup {
        occurrence: TargetOccurrenceId(occurrence),
        restriction: TargetSpecId(restriction),
        targets,
    }
}

#[test]
fn filtering_preserves_group_identity_repetitions_and_original_division_indices() {
    let policy = Policy::default();
    let groups = [
        group(8, 2, vec![1, 4, 4, 3]),
        group(3, 1, vec![4, 1]),
        group(9, 2, vec![]),
    ];
    let before = groups.clone();
    let result = filter(&policy, groups.iter().map(Into::into)).unwrap();
    assert_eq!(result.groups.len(), 3);
    for (filtered, selected) in result.groups.iter().zip(&groups) {
        assert_eq!(filtered.occurrence, selected.occurrence);
        assert_eq!(filtered.restriction, selected.restriction);
        assert_eq!(filtered.selected_count, selected.targets.len());
    }
    assert_eq!(result.groups[0].targets, [(1, 4), (2, 4)]);
    assert_eq!(result.groups[1].targets, [(1, 1)]);
    assert!(result.groups[2].targets.is_empty());
    assert!(!result.all_illegal());
    assert_eq!(result.into_targets().collect::<Vec<_>>(), [4, 4, 1]);
    assert_eq!(groups, before);
    assert_eq!(
        *policy.calls.borrow(),
        [
            (2, 0),
            (2, 1),
            (2, 4),
            (2, 4),
            (2, 3),
            (1, 0),
            (1, 4),
            (1, 1),
            (2, 0)
        ]
    );
}

#[test]
fn empty_and_optional_groups_do_not_stop_resolution_but_all_illegal_targets_do() {
    for (groups, expected) in [
        (vec![], false),
        (vec![group(1, 1, vec![])], false),
        (vec![group(1, 1, vec![2]), group(2, 1, vec![])], true),
        (vec![group(1, 1, vec![2]), group(2, 1, vec![1])], false),
    ] {
        let result = filter(&Policy::default(), groups.iter().map(Into::into)).unwrap();
        assert_eq!(result.all_illegal(), expected);
    }
}

#[test]
fn binding_and_query_failures_stop_without_partial_results_even_for_empty_groups() {
    let policy = Policy::default();
    let groups = [
        group(1, 1, vec![1]),
        group(2, 0, vec![]),
        group(3, 1, vec![3]),
    ];
    assert_eq!(
        filter(&policy, groups.iter().map(Into::into)),
        Err("binding")
    );
    assert_eq!(*policy.calls.borrow(), [(1, 0), (1, 1), (0, 0)]);
    let policy = Policy::default();
    let groups = [group(1, 1, vec![1, 99, 3]), group(2, 1, vec![5])];
    assert_eq!(filter(&policy, groups.iter().map(Into::into)), Err("query"));
    assert_eq!(*policy.calls.borrow(), [(1, 0), (1, 1), (1, 99)]);
}
