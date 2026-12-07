use super::*;

const SCENARIO: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/mtg/lethal_bolt_disconnect.textproto"
));
const COMPLETE_COMBAT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/mtg/complete_combat_game.textproto"
));
const COMPLETE_EMPTY_LIBRARY: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/mtg/complete_empty_library_game.textproto"
));
const CARDS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/vertical-slice.jsonl"
));

#[test]
fn lethal_bolt_scenario_crosses_all_vertical_slice_paths() {
    let report = run_text_scenario(
        SCENARIO,
        CardPack::from_json_lines(CARDS).expect("cardpack"),
    )
    .expect("scenario");

    // One step pays for Bolt with the floating red: a payment spends
    // floating mana only as chosen.
    assert_eq!(report.steps, 8);
    assert_eq!(report.committed_batches, 5);
    assert_eq!(report.protocol_frames, 8);
    assert_eq!(report.reconnects, 1);
    assert!(report.snapshot_round_trips >= 7);
    assert!(report.production_replay_checked);
    assert!(report.audit_replay_checked);
}

#[test]
fn complete_combat_game_crosses_all_execution_paths() {
    let report = run_text_scenario(
        COMPLETE_COMBAT,
        CardPack::from_json_lines(CARDS).expect("cardpack"),
    )
    .expect("complete combat scenario");

    // Two steps pay with floating mana, which a payment spends only as
    // chosen.
    assert_eq!(report.steps, 63);
    assert_eq!(report.protocol_frames, 63);
    assert_eq!(report.reconnects, 1);
    assert!(report.snapshot_round_trips >= 61);
    assert!(report.production_replay_checked);
    assert!(report.audit_replay_checked);
}

#[test]
fn complete_empty_library_game_crosses_all_execution_paths() {
    let report = run_text_scenario(
        COMPLETE_EMPTY_LIBRARY,
        CardPack::from_json_lines(CARDS).expect("cardpack"),
    )
    .expect("complete empty-library scenario");

    assert_eq!(report.steps, 20);
    assert_eq!(report.protocol_frames, 20);
    assert_eq!(report.reconnects, 1);
    assert!(report.snapshot_round_trips >= 20);
    assert!(report.production_replay_checked);
    assert!(report.audit_replay_checked);
}
