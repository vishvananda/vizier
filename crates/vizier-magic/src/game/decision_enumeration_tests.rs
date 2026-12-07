use super::*;
use crate::state::VariableId;

fn variable(id: u32, minimum: i64, maximum: i64) -> PendingVariable {
    PendingVariable {
        allowed_values: Vec::new(),
        id: VariableId(id),
        minimum: minimum.into(),
        maximum: maximum.into(),
    }
}

#[test]
fn numeric_domain_enumerates_joint_assignments_and_exact_limit_completeness() {
    let variables = [variable(7, -1, 1), variable(2, 9, 10)];
    let all = variable_assignments(&variables, 6).unwrap();
    assert!(all.complete);
    let values: Vec<_> = all
        .choices
        .iter()
        .map(|choice| {
            choice
                .iter()
                .map(|selection| (selection.variable.0, selection.value.get()))
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(
        values,
        vec![
            vec![(7, -1), (2, 9)],
            vec![(7, -1), (2, 10)],
            vec![(7, 0), (2, 9)],
            vec![(7, 0), (2, 10)],
            vec![(7, 1), (2, 9)],
            vec![(7, 1), (2, 10)]
        ]
    );
    for limit in 0..6 {
        let prefix = variable_assignments(&variables, limit).unwrap();
        assert!(!prefix.complete);
        assert_eq!(prefix.choices, all.choices[..limit]);
    }
}

#[test]
fn numeric_domain_handles_full_i64_ranges_without_overflow_or_unbounded_work() {
    let full = variable_assignments(&[variable(0, i64::MIN, i64::MAX)], 2).unwrap();
    assert!(!full.complete);
    assert_eq!(full.choices[1][0].value.get(), i64::MIN + 1);
    let last = variable_assignments(&[variable(0, i64::MAX, i64::MAX)], 1).unwrap();
    assert!(last.complete);
    assert_eq!(last.choices[0][0].value.get(), i64::MAX);
    let many: Vec<_> = (0..64).map(|id| variable(id, 0, i64::MAX)).collect();
    assert_eq!(variable_assignments(&many, 1).unwrap().choices.len(), 1);
}

#[test]
fn numeric_domain_rejects_invalid_requests_before_enumeration() {
    for variables in [
        vec![],
        vec![variable(0, 2, 1)],
        vec![variable(0, 0, 1), variable(0, 0, 1)],
    ] {
        assert_eq!(
            variable_assignments(&variables, 0),
            Err(DecisionEnumerationError::InvalidRequest)
        );
    }
    assert_eq!(
        variable_assignments(&[variable(0, 0, 1)], 1025),
        Err(DecisionEnumerationError::Limit)
    );
    let variables: Vec<_> = (0..65).map(|id| variable(id, 0, 0)).collect();
    assert_eq!(
        variable_assignments(&variables, 1),
        Err(DecisionEnumerationError::Limit)
    );
}

#[test]
fn sparse_variable_domain_enumerates_only_advertised_values() {
    let choices =
        [PendingVariable::from_sorted_values(VariableId(0), vec![1.into(), 3.into()]).unwrap()];
    let enumerated = variable_assignments(&choices, 2).unwrap();
    assert!(enumerated.complete);
    assert_eq!(enumerated.choices[0][0].value.get(), 1);
    assert_eq!(enumerated.choices[1][0].value.get(), 3);
}
