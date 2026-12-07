//! The same foundation and exemplar inputs cross both command boundaries.
use crate::ExecutionPath;

pub(crate) fn paired_foundations_and_exemplars() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let mut cases = [
        "artifact",
        "choose-regeneration",
        "damage",
        "damage-choice",
        "destruction",
        "exile",
        "indestructible-aura",
        "multiple-auras",
        "ordinary-aura",
        "preserve-regeneration",
        "simultaneous",
        "zero-toughness",
    ]
    .into_iter()
    .map(|slug| format!("compliance/cases/foundation/05-effects/umbra-armor-{slug}.mtg"))
    .collect::<Vec<_>>();
    cases.extend(
        ["boar-umbra", "eel-umbra", "eland-umbra", "spider-umbra"]
            .into_iter()
            .map(|slug| format!("compliance/cases/sets/ROE/{slug}.mtg")),
    );
    let sources = cases
        .iter()
        .map(|relative| std::fs::read(root.join(relative)).expect("source"))
        .collect::<Vec<_>>();
    let borrowed = sources.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let oracle = include_str!("../../../fixtures/cards/umbra-armor-exemplars.jsonl")
        .lines()
        .map(|line| {
            serde_json::from_str::<vizier_content_magic::CardSource>(line).expect("Oracle row")
        })
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources_with_oracle(&borrowed, &oracle)
        .expect("fixture compiler");
    for (relative, source) in cases.iter().zip(&sources) {
        let native = run(source, relative, ExecutionPath::Native);
        assert_eq!(
            native.code,
            0,
            "native {relative}: {}",
            String::from_utf8_lossy(&native.output)
        );
        let recipient_source = String::from_utf8(source.clone())
            .expect("source UTF-8")
            .replacen("tags = [", "tags = [\"boundary:recipient-root-order\", ", 1);
        let recipient = run(
            recipient_source.as_bytes(),
            relative,
            ExecutionPath::PlayerView,
        );
        assert_eq!(
            recipient.code,
            0,
            "PlayerView {relative}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(
            recipient.output, native.output,
            "paired observation {relative}"
        );
    }
}

#[test]
fn original_noncreature_artifact_umbra_is_paired() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "foundation.effects.umbra_armor_artifact",
        include_bytes!("testdata/umbra-armor-artifact-original.mtg").as_slice(),
        include_str!("testdata/umbra-armor-artifact-original.check"),
    )]);
}
