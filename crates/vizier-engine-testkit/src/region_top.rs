use vizier_engine::region_top::{TopWindowError, collect_top_windows};

fn top_windows_capture_all_owners_and_omit_empty_regions() {
    let regions = [vec![1, 2], vec![], vec![3], vec![4, 5, 6]];
    let collect = |count, bound| {
        collect_top_windows(&[0, 1, 2, 3], count, bound, |owner, n| {
            let region = &regions[*owner];
            Ok::<_, ()>(region[region.len().saturating_sub(n)..].to_vec())
        })
    };
    assert_eq!(collect(1, 4), Ok(vec![2, 3, 6]));
    assert_eq!(collect(2, 5), Ok(vec![1, 2, 3, 5, 6]));
    assert_eq!(collect(0, 0), Ok(vec![]));
    assert_eq!(collect(1, 2), Err(TopWindowError::BoundExceeded));
    assert_eq!(collect(6, 5), Err(TopWindowError::BoundExceeded));
}

fn missing_knowledge_and_oversized_windows_fail_closed() {
    assert_eq!(
        collect_top_windows(&[1, 2], 1, 2, |owner, _| {
            if *owner == 1 {
                Ok(vec![7])
            } else {
                Err("private")
            }
        }),
        Err(TopWindowError::Access("private"))
    );
    assert_eq!(
        collect_top_windows(&[1], 1, 2, |_, _| Ok::<_, ()>(vec![7, 8])),
        Err(TopWindowError::BoundExceeded)
    );
}

pub(crate) fn assert_top_window_contract() {
    top_windows_capture_all_owners_and_omit_empty_regions();
    missing_knowledge_and_oversized_windows_fail_closed();
}
