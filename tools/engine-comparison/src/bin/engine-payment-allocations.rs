//! Allocation traffic for resource matching; no CPU timing claims.
#[path = "../allocation.rs"]
mod allocation;
#[path = "../../../../crates/vizier-engine/src/payment_reference.rs"]
mod reference;

use serde_json::{Value, json};
use std::hint::black_box;
use vizier_engine::payment::{Allocation, allocate};

#[global_allocator]
static ALLOCATOR: allocation::Allocator = allocation::Allocator;

type Matcher = fn(&[i64], &[i64], &[Vec<usize>], &[usize], &[bool]) -> Option<Allocation>;

struct Case {
    name: String,
    capacities: Vec<i64>,
    requirements: Vec<i64>,
    eligible: Vec<Vec<usize>>,
    order: Vec<usize>,
    covered: Vec<bool>,
}

fn measure(case: &Case, matcher: Matcher) -> (Option<Allocation>, Value) {
    allocation::begin();
    let result = black_box(matcher(
        black_box(&case.capacities),
        black_box(&case.requirements),
        black_box(&case.eligible),
        black_box(&case.order),
        black_box(&case.covered),
    ));
    let (calls, bytes, peak) = allocation::end();
    (
        result,
        json!({"calls": calls, "requested_bytes": bytes, "peak_extra_live_bytes": peak}),
    )
}

fn row(case: Case) -> Value {
    let (expected, before) = measure(&case, reference::allocate);
    let (actual, after) = measure(&case, allocate);
    assert_eq!(actual, expected, "{}", case.name);
    json!({"case": case.name, "resource_units": case.capacities.len(),
        "requirements": case.requirements.len(), "before": before, "after": after})
}

fn one_requirement(units: usize, amount: i64) -> Case {
    Case {
        name: format!(
            "{}_{units}",
            if amount == 0 { "exhausted" } else { "direct" }
        ),
        capacities: vec![amount; units],
        requirements: vec![1],
        eligible: vec![(0..units).collect()],
        order: vec![0],
        covered: vec![false],
    }
}

fn chain(units: usize) -> Case {
    let mut eligible = (0..units - 1).map(|i| vec![i, i + 1]).collect::<Vec<_>>();
    eligible.push(vec![0]);
    Case {
        name: format!("residual_chain_{units}"),
        capacities: vec![1; units],
        requirements: vec![1; units],
        eligible,
        order: (0..units).collect(),
        covered: vec![false; units],
    }
}

fn main() {
    let mut cases = vec![one_requirement(0, 0)];
    for units in [1, 8, 64, 1025] {
        cases.push(one_requirement(units, 1));
        cases.push(one_requirement(units, 0));
    }
    cases.extend([chain(2), chain(11), chain(65)]);
    cases.push(Case {
        name: "partial_across_units".into(),
        capacities: vec![2, 1],
        requirements: vec![4],
        eligible: vec![vec![0, 1]],
        order: vec![0],
        covered: vec![false],
    });
    cases.push(Case {
        name: "covered_large_requirement".into(),
        capacities: vec![0],
        requirements: vec![i64::MAX],
        eligible: vec![vec![]],
        order: vec![0],
        covered: vec![true],
    });
    cases.push(Case {
        name: "zero_requirement".into(),
        capacities: vec![i64::MAX],
        requirements: vec![0],
        eligible: vec![vec![0]],
        order: vec![0],
        covered: vec![false],
    });
    cases.push(Case {
        name: "no_eligible_units".into(),
        capacities: vec![1; 64],
        requirements: vec![1],
        eligible: vec![vec![]],
        order: vec![0],
        covered: vec![false],
    });
    let rows = cases.into_iter().map(row).collect::<Vec<_>>();
    println!("{}", serde_json::to_string_pretty(&json!({
        "note": "Production resource matcher versus the independent frozen ce70f5f114 allocator, with identical inputs and exact paid/unpaid output checks. Input construction and assertions are outside allocation windows. This measures calls, requested bytes and peak extra live bytes, not CPU time or game admission.",
        "rows": rows,
    })).unwrap());
}
