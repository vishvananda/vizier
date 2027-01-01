use crate::harness;

#[test]
fn optional_end_step_from_both_roots() {
    harness::check(include_str!("mind_stone.jsonl"), harness::MIND);
}
