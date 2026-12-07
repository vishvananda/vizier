//! Recipient impact: compositions of the existing temporary-controller, discard
//! payment, player attachment, optional draw, and zone-change-successor shapes.
//! Owners: `activation_grant_origin`, `class_level`, `query_context`, `state_based`,
//! `optional_draw_program`, `semantic_announcement_visibility`, `player_view_optional_draw_wait` and
//! the shared typed IR. The positive/negative aura-granted-controls fixtures
//! exercise the initial view, payment, held activation, source departure,
//! resolution and expiration. Both recipients round-trip their wire views and
//! independently reconstruct held roots below. Unified integration admission
//! remains unverified by this packet.
use crate::ExecutionPath;

const CASES: &[(&str, u8)] = &[
    ("control-active", 0),
    ("control-requires-untapped", 1),
    ("control-expires", 0),
    ("control-no-haste", 1),
    ("control-requires-discard", 1),
    ("control-rejects-land", 1),
    ("ransom-repeat", 0),
    ("ransom-prevents-block", 1),
    ("ransom-requires-payment", 1),
    ("ransom-departed", 0),
    ("ransom-prevents-attack", 1),
    ("ransom-sorcery-only", 1),
    ("ransom-other-controller", 0),
    ("opponent-draw-accept", 0),
    ("opponent-ignores-controller", 0),
    ("opponent-draw-decline", 0),
    ("opponent-draw-wrong-chooser", 1),
    ("opponent-rejects-self", 1),
    ("opponent-skip-draw", 0),
    ("return-death", 0),
    ("return-exile-planeswalker", 0),
    ("return-source-removed", 0),
    ("return-does-not-follow", 0),
    ("return-ignores-hand", 0),
    ("return-rejects-opponent", 1),
];

pub(crate) fn cases_agree(group: &str) {
    let cases = CASES
        .iter()
        .copied()
        .filter(|(name, _)| name.starts_with(group))
        .collect::<Vec<_>>();
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/aura-granted-controls"
    ));
    let sources = cases
        .iter()
        .map(|(name, _)| std::fs::read(root.join(format!("{name}.mtg"))).unwrap())
        .collect::<Vec<_>>();
    let refs = sources.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&refs).unwrap();
    let mut failures = Vec::new();
    for ((name, expected), source) in cases.iter().zip(&sources) {
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = run(source, name, path);
            let output = String::from_utf8_lossy(&result.output);
            if result.code != *expected {
                failures.push(format!(
                    "{name}, {path:?}: expected {expected}, got {}: {output}",
                    result.code
                ));
            } else if *expected == 0 {
                let check = std::fs::read_to_string(root.join(format!("{name}.check"))).unwrap();
                for fact in check
                    .lines()
                    .filter(|line| !line.is_empty() && *line != "legal;")
                {
                    if !output.lines().any(|line| line == fact) {
                        failures.push(format!("{name}, {path:?}: missing {fact}: {output}"));
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn granted_control_roots_agree() {
    use crate::activated_aura_packet_review_tests::roots::{fixture, settle};
    use crate::player_view_retained_cost_tests::roots::truth;
    use vizier_core::{MatchId, PlayerId};
    use vizier_magic::MagicEngine;
    use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};
    let control = include_str!("testdata/aura-granted-control-active.mtg");
    let ransom = include_str!("testdata/aura-ransom-repeat.mtg");
    let psychic = include_str!(
        "../../../compliance/cases/foundation/aura-granted-controls/opponent-draw-accept.mtg"
    );
    let ghost =
        include_str!("../../../compliance/cases/foundation/aura-granted-controls/return-death.mtg");
    let cases = vec![
        fixture(control, "A cast @aura as $aura targeting $land;"),
        fixture(
            control,
            "A cast @aura as $aura targeting $land; A pass priority; B activate $land ability printed 1 targeting $target hold choosing { discard = $discard; };",
        ),
        fixture(
            ransom,
            "A cast @aura as $aura targeting $target; A activate $target ability printed 1 hold;",
        ),
        fixture(
            psychic,
            "A cast oracle \"d2458d63-c627-4e75-8bda-23bca38cae93\" as $aura targeting B; A pass priority; B cast $spell;",
        ),
        fixture(
            ghost,
            "A cast \"Kaya's Ghostform\" as $aura targeting $target; A cast \"Bilbo's Deadly Slice\" as $destroy targeting $target hold; A pass priority; B pass priority;",
        ),
    ].into_boxed_slice();
    for (index, engine) in cases.iter().enumerate() {
        for viewer in [PlayerId(1), PlayerId(2)] {
            let graph = engine.semantic_reference_graph(viewer).expect("export");
            let graph = decode_reference_graph(
                &encode_reference_graph(&graph).unwrap(),
                engine.card_pack(),
            )
            .unwrap();
            for accept in [false, true] {
                let mut root = MagicEngine::from_semantic_graph(
                    MatchId([205; 16]),
                    [205; 32],
                    engine.card_pack().clone(),
                    &graph,
                    &truth(engine, &graph),
                )
                .unwrap_or_else(|error| panic!("case {index}, viewer {viewer:?}: {error:?}"));
                assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
                let mut native = engine.clone();
                settle(&mut root, accept);
                settle(&mut native, accept);
                assert_eq!(
                    root.semantic_reference_graph(viewer).unwrap(),
                    native.semantic_reference_graph(viewer).unwrap(),
                    "case {index}, viewer {viewer:?}, accept {accept}"
                );
            }
        }
    }
}
