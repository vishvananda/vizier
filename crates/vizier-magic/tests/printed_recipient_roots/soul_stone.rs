use crate::harness;

const SOURCE: &str = include_str!("soul_stone.jsonl");

#[test]
fn exile_cost_and_upkeep_from_both_roots() {
    harness::check(SOURCE, harness::SOUL);
}

#[test]
fn exile_and_return_does_not_copy_harness() {
    let mut rows = SOURCE.lines().collect::<Vec<_>>();
    for line in include_str!("mind_stone.jsonl").lines() {
        if !rows.contains(&line) {
            rows.push(line);
        }
    }
    harness::check_successor(&rows.join("\n"));
}
