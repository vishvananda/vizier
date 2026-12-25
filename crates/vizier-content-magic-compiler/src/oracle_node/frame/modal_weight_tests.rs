use super::*;

#[test]
fn weighted_mode_without_a_budget_is_refused_before_lowering_its_body() {
    let mode: ir::Mode = serde_json::from_value(serde_json::json!({
        "announcement": {"modes": null, "targets": []},
        "body": {"instructions": []},
        "requires": null,
        "weight": 2
    }))
    .unwrap();
    assert!(lower_mode(&mut Lowering::default(), Frame::Spell, &mode, false).is_err());
}
