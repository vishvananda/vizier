//! Skulk has the same blocking boundary through native and recipient commands.
use crate::ExecutionPath;

pub(crate) fn foundation_power_boundaries_agree_through_both_recipients() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/skulk/rejects-greater-power", 1),
        ("foundation/skulk/allows-equal-power", 0),
        ("foundation/skulk/allows-lower-power", 0),
        ("foundation/skulk/negative-power", 1),
        ("foundation/skulk/near-miss-without-keyword", 0),
        ("foundation/skulk/blocker-keyword-only", 0),
        ("foundation/skulk/current-attacker-power", 0),
        ("foundation/skulk/current-blocker-power", 1),
    ]);
}

pub(crate) fn canonical_exemplars_accept_equal_blockers_and_refuse_greater_blockers() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let cases = [
        "sets/SOI/furtive-homunculus",
        "sets/SOI/farbog-revenant",
        "sets/EMN/vampire-cutthroat",
        "sets/SOI/rancid-rats",
    ]
    .map(|case| {
        let relative = format!("compliance/cases/{case}.mtg");
        let source = std::fs::read_to_string(root.join(&relative)).unwrap();
        (relative, source)
    });
    let sources = cases
        .iter()
        .map(|(_, source)| source.as_bytes())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (relative, source) in cases {
        let native = run(source.as_bytes(), &relative, ExecutionPath::Native);
        let recipient = run(source.as_bytes(), &relative, ExecutionPath::PlayerView);
        assert_eq!(
            native.code,
            0,
            "{relative}: {}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(
            recipient.code,
            0,
            "{relative}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(recipient.output, native.output, "{relative}");
        let forbidden = source.replace(
            "B block [$blocker -> $fighter];",
            "B block [$large -> $evader];",
        );
        assert_ne!(forbidden, source);
        let native = run(forbidden.as_bytes(), &relative, ExecutionPath::Native);
        let recipient = run(forbidden.as_bytes(), &relative, ExecutionPath::PlayerView);
        assert_eq!(native.code, 1, "{relative}");
        assert_eq!(native.output, b"illegal_blocker", "{relative}");
        assert_eq!(recipient.code, 1, "{relative}");
        assert!(
            recipient.output == b"illegal_blocker"
                || recipient.output.starts_with(
                    b"PlayerView action binding: InvalidAction; intent=Some(DeclareBlockers"
                ),
            "{relative}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
    }
}

pub(crate) fn deathtouch_trade_retains_damage_sources_and_blocking_relations() {
    crate::player_view_retained_cost_tests::compare_cases(&[(
        "foundation/skulk/deathtouch-trade",
        0,
    )]);
}

pub(crate) fn retained_and_public_damage_histories_agree() {
    deathtouch_trade_retains_damage_sources_and_blocking_relations();
    crate::player_view_retained_cost_tests::compare_cases(&[
        (
            "foundation/05-effects/returned-creature-sacrificed-when-source-leaves",
            0,
        ),
        ("sets/ICE/krovikan-vampire", 0),
        ("sets/ICE/seraph", 0),
    ]);
}
