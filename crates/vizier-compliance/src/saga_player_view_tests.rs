use crate::ExecutionPath;

#[test]
fn saga_chapters_agree_through_independent_player_view_roots() {
    crate::read_ahead_foundation_tests::treaty_exemplar_agrees_through_both_recipient_roots();
    crate::team_pump_packet_tests::saga_amasses_an_existing_army_and_adds_lore_after_its_controllers_draw();

    let mut run = crate::adapter::fixture_session_with_path();
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    for name in [
        "saga-before-final-chapter",
        "saga-departed-source-stays-away",
        "saga-final-draw-sacrificed",
        "saga-opponent-main-no-lore",
        "saga-return-transformed",
        "saga-single-face-exiled",
    ] {
        let relative = format!("compliance/cases/foundation/05-effects/{name}.mtg");
        let source = std::fs::read(root.join(&relative)).unwrap();
        let native = run(&source, &relative, ExecutionPath::Native);
        assert_eq!(
            native.code,
            0,
            "{relative}: {}",
            String::from_utf8_lossy(&native.output)
        );
        let recipient = run(&source, &relative, ExecutionPath::PlayerView);
        assert_eq!(
            recipient.code,
            0,
            "{relative}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(recipient.output, native.output, "{relative}");
    }
}

#[test]
fn read_ahead_effect_entries_agree_through_player_view() {
    crate::read_ahead_foundation_tests::entry_variants_agree_through_both_recipient_roots();
}
