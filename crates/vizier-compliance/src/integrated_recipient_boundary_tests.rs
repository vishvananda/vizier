//! Native expectations, wire views and independent roots for merged state owners.
use crate::ExecutionPath;

fn cases(names: &[&str]) {
    compare_cases(names, true);
}

fn compare_cases(names: &[&str], independent_roots: bool) {
    let mut run = crate::adapter::fixture_session_with_path();
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases"
    ));
    for name in names {
        let path = root.join(format!("{name}.mtg"));
        let original = std::fs::read_to_string(&path).unwrap();
        let source =
            original.replacen("tags = [", "tags = [\"boundary:recipient-root-order\", ", 1);
        let source = if independent_roots { source } else { original };
        let expected = std::fs::read_to_string(path.with_extension("check")).unwrap();
        let native = run(
            source.as_bytes(),
            path.to_str().unwrap(),
            ExecutionPath::Native,
        );
        assert_eq!(
            native.code,
            u8::from(expected.starts_with("illegal;")),
            "{name}: {}",
            String::from_utf8_lossy(&native.output)
        );
        let recipient = run(
            source.as_bytes(),
            path.to_str().unwrap(),
            ExecutionPath::PlayerView,
        );
        assert_eq!(
            recipient.code,
            native.code,
            "{name}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(recipient.output, native.output, "{name}");
    }
}

#[test]
fn splice_nonmana_selections_rebuild_for_both_recipients() {
    cases(&["foundation/02-casting/splice-nonmana-paid"]);
}

#[test]
fn crafted_ability_uses_rebuild_and_keep_the_turn_limit() {
    cases(&[
        "foundation/05-effects/craft-activated-granted-abilities",
        "foundation/05-effects/craft-activated-once-per-turn",
        "foundation/05-effects/craft-activated-once-control",
        "foundation/05-effects/craft-activated-distinct-instances-control",
    ]);
}

#[test]
fn created_token_batch_delayed_exile_rebuilds_exact_incarnations() {
    cases(&[
        "foundation/planeswalkers/elementals-end-step",
        "foundation/05-effects/power-token-batch-delayed-exile",
        "foundation/05-effects/power-token-batch-excludes-unrelated",
    ]);
}

#[test]
fn converge_entry_discard_rebuilds_without_repeating_the_draw() {
    cases(&["foundation/converge-consumers/entry-draw"]);
}

#[test]
fn evoke_and_harmonize_keep_existing_payment_paths() {
    compare_cases(&["sets/MH2/grief", "sets/TDM/roamer-s-routine"], false);
}
