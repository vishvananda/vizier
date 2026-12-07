use vizier_engine::trigger::expand_instances;

pub(crate) fn observations_preserve_grant_counts_without_repeating_definitions() {
    for definitions in [vec![3, 1, 2, 1, 3], vec![1, 2, 3], vec![3, 2, 1]] {
        let mut visited = Vec::new();
        let actual = expand_instances(definitions, |id| {
            visited.push(id);
            Ok::<_, ()>(match id {
                1 => 2,
                2 => 0,
                3 => 3,
                _ => unreachable!(),
            })
        })
        .unwrap();
        assert_eq!(actual, [1, 1, 3, 3, 3]);
        assert_eq!(visited, [1, 2, 3]);
    }
}

pub(crate) fn failed_count_refuses_the_observation_batch() {
    let mut visited = Vec::new();
    let actual = expand_instances([3, 2, 1, 2], |id| {
        visited.push(id);
        if id == 2 {
            Err("unavailable count")
        } else {
            Ok(2)
        }
    });
    assert_eq!(actual, Err("unavailable count"));
    assert_eq!(visited, [1, 2]);
}
