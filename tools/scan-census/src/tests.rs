use super::*;

fn scan(source: &str) -> Vec<Value> {
    let syntax = syn::parse_file(source).expect("fixture syntax");
    let mut census = Census {
        file: "fixture.rs".into(),
        lines: source.lines().collect(),
        functions: Vec::new(),
        test: false,
        repeated_depth: 0,
        rows: Vec::new(),
        macro_count: 0,
    };
    census.visit_file(&syntax);
    census.rows
}

#[test]
fn bulk_operations_and_shared_clones_are_candidates_without_type_claims() {
    let rows = scan(
        r#"fn work() {
            let saved = flow.clone();
            let shared = Arc::clone(&state);
            rows.retain(|row| wanted.contains(&row.id));
            rows.sort_unstable_by_key(|row| effects.iter().filter(|e| e.id == row.id).count());
            let result = custom_rows().collect::<Vec<_>>();
            let other = Vec::from_iter(custom_rows());
        }"#,
    );
    let actual = rows
        .iter()
        .map(|row| {
            (
                row["operation"].as_str().unwrap(),
                row["category"].as_str().unwrap(),
                row["syntactic_repeated_depth"].as_u64().unwrap(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        actual,
        [
            ("clone", "copy_candidate", 0),
            ("clone", "copy_candidate", 0),
            ("retain", "bulk_candidate", 0),
            ("contains", "membership_candidate", 1),
            ("sort_unstable_by_key", "ordering_candidate", 0),
            ("iter", "collection", 1),
            ("collect", "materialization_candidate", 0),
            ("from_iter", "materialization_candidate", 0),
        ]
    );
    assert!(rows.iter().all(|row| row["function"] == "work"));
}

#[test]
fn helper_consumers_reveal_nested_work_and_keep_explicit_iterator_counts() {
    let rows = scan(
        r#"fn work() {
            custom_rows().for_each(|row| {
                let present = other_rows().any(|other| other == row);
                for item in rows.iter() { item.clone(); }
            });
            let counted = rows.iter().map(|row| row.id).count();
            let owned = rows.iter().cloned().collect::<Vec<_>>();
        }"#,
    );
    let unresolved = rows
        .iter()
        .filter(|row| row["category"] == "unresolved_iterator_consumer")
        .map(|row| {
            (
                row["operation"].as_str().unwrap(),
                row["syntactic_repeated_depth"].as_u64().unwrap(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(unresolved, [("for_each", 0), ("any", 1)]);
    assert_eq!(
        rows.iter().filter(|row| row["operation"] == "iter").count(),
        3
    );
    assert_eq!(
        rows.iter().filter(|row| row["operation"] == "for").count(),
        0
    );
    let clone = rows.iter().find(|row| row["operation"] == "clone").unwrap();
    assert_eq!(clone["syntactic_repeated_depth"], 2);
}

#[test]
fn references_tests_and_unrecognized_calls_remain_distinct() {
    let rows = scan(
        r#"fn reference_check() { values.to_vec(); helper(); }
        #[cfg(test)] mod tests { fn verify() { values.clear(); } }
        fn production() { indexed.contains_key(&key); helper(); }"#,
    );
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["reference_or_validation_name"], true);
    assert_eq!(rows[0]["test_source"], false);
    assert_eq!(rows[1]["test_source"], true);
    assert_eq!(rows[2]["test_source"], false);
    assert_eq!(rows[2]["category"], "membership_candidate");
}

#[test]
fn associated_bulk_callbacks_also_mark_repeated_arguments() {
    let rows = scan(
        r#"fn work() {
            Vec::retain(&mut rows, |row| others.contains(&row.id));
            let count = custom_rows().partition(|row| peers().any(|peer| peer == row));
        }"#,
    );
    let nested = rows
        .iter()
        .filter(|row| row["syntactic_repeated_depth"] == 1)
        .map(|row| row["operation"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(nested, ["contains", "any"]);
}
