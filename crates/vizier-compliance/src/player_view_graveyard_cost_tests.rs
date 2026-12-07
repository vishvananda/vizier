//! Local proof on base 5619296c23e91be1d428b4cf2d16c6b0c3b4a04c.
//! The new graveyard-creature restriction supplies a Magic count to the shared
//! `query_aggregate` and `cost_adjustments` owners. Native/PlayerView comparisons
//! exercise initial views, issued casts/payments, live graveyard changes and
//! resolution, with both recipients wire-round-tripped and independently rebuilt.
//! Positive/negative proofs: `foundation.graveyard_cost.eligible_cards`,
//! `foundation.graveyard_cost.excluded_cards`, and the paired graveyard-cast cases.
//! Escape reuses the existing public cast-method marker on its spell face.
//! Integration checkout admission remains unverified.
use crate::player_view_retained_cost_tests::roots::{held_case, truth};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic::{CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

#[test]
fn exact_graveyard_creature_discounts_preserve_escape_receipts() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "graveyard creature discount applied to the chosen escape cost",
            include_bytes!("testdata/cast-from-graveyard-original.mtg"),
            include_str!("testdata/cast-from-graveyard-original.check"),
        ),
        (
            "remaining generic escape cost underpaid",
            include_bytes!("testdata/cast-from-graveyard-underpaid-original.mtg"),
            include_str!("testdata/cast-from-graveyard-underpaid-original.check"),
        ),
    ]);
}

#[test]
fn graveyard_foundations_and_exemplars_agree_through_player_views() {
    compare_foundations(&[
        ("foundation/graveyard-cost/cast-from-graveyard", 0),
        ("foundation/graveyard-cost/cast-from-graveyard-underpaid", 1),
        ("foundation/graveyard-cost/eligible-cards", 0),
        ("foundation/graveyard-cost/excluded-cards", 1),
        ("foundation/graveyard-cost/empty-graveyard", 1),
        ("foundation/graveyard-cost/full-cost", 0),
        ("foundation/graveyard-cost/scaled-discount", 0),
        ("foundation/graveyard-cost/colored-floor", 1),
        ("foundation/graveyard-cost/self-only", 1),
        ("foundation/graveyard-cost/current-cards", 1),
    ]);
    current_cards_refuses_only_after_the_graveyard_changes();
    exemplars_agree_through_player_views();
}

// Root-order audit deliberately selects PlayerView. Remove only that audit
// tag from the native reference, retaining it on the recipient execution.
fn compare_foundations(cases: &[(&str, u8)]) {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let cases = cases
        .iter()
        .map(|(case, expected)| {
            let relative = format!("compliance/cases/{case}.mtg");
            let source = std::fs::read_to_string(root.join(&relative)).unwrap();
            (relative, source, *expected)
        })
        .collect::<Vec<_>>();
    let sources = cases
        .iter()
        .map(|(_, source, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (relative, source, expected) in cases {
        let native_source = source.replace(", \"boundary:recipient-root-order\"", "");
        assert_ne!(native_source, source, "missing recipient audit: {relative}");
        let native = run(
            native_source.as_bytes(),
            &relative,
            crate::ExecutionPath::Native,
        );
        let recipient = run(
            source.as_bytes(),
            &relative,
            crate::ExecutionPath::PlayerView,
        );
        assert_eq!(
            native.code,
            expected,
            "{relative}: native: {}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(
            recipient.code,
            expected,
            "{relative}: recipient: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        if expected == 0 {
            assert_eq!(native.output, recipient.output, "{relative}");
        }
    }
}

#[test]
fn graveyard_cost_rebuilds_for_both_recipients() {
    for (source, reduction) in [
        (
            include_str!("../../../compliance/cases/foundation/graveyard-cost/eligible-cards.mtg"),
            2_i64,
        ),
        (
            include_str!("testdata/cast-from-graveyard-original.mtg"),
            1_i64,
        ),
    ] {
        // Native setup holds the spell; re-export below audits the root explicitly.
        let source = source.replace(", \"boundary:recipient-root-order\"", "");
        let held = held_case(&source);
        let restored = MagicEngine::from_serialization_record(
            held.card_pack().clone(),
            held.serialization_record(),
        )
        .expect("checkpoint");
        assert_eq!(restored.serialization_record(), held.serialization_record());
        for viewer in [PlayerId(1), PlayerId(2)] {
            let graph = held
                .semantic_reference_graph(viewer)
                .expect("graveyard cost export");
            let paid = graph.stack[0]
                .references
                .paid_cost
                .as_ref()
                .expect("paid graveyard spell");
            let locked = paid.locked.as_ref().expect("locked graveyard cost");
            assert_eq!(locked.reductions.len(), 1);
            assert_eq!(locked.reductions[0].amount, reduction.into());
            let decoded = decode_reference_graph(
                &encode_reference_graph(&graph).expect("encode"),
                held.card_pack(),
            )
            .expect("decode");
            assert_eq!(decoded, graph);
            let mut root = MagicEngine::from_semantic_graph(
                MatchId([167; 16]),
                [167; 32],
                held.card_pack().clone(),
                &decoded,
                &truth(&held, &graph),
            )
            .expect("independent graveyard root");
            let diagnostic = vizier_magic::HypotheticalPosition::from_recipient_graph(
                held.card_pack().clone(),
                &decoded,
                &truth(&held, &graph),
                [167; 32],
            )
            .expect("recipient root");
            vizier_magic::fault_capture::arm();
            let reexport = diagnostic.recipient_graph(viewer);
            let notes = vizier_magic::fault_capture::notes();
            vizier_magic::fault_capture::disarm();
            let reexport = reexport.unwrap_or_else(|error| {
                panic!("graveyard root export for {viewer:?}: {error:?}; {notes:?}")
            });
            assert_eq!(reexport.stack, graph.stack);
            assert_eq!(
                root.semantic_reference_graph(viewer)
                    .expect("re-export")
                    .stack,
                graph.stack
            );
            let mut native = held.clone();
            settle(&mut native);
            settle(&mut root);
            for recipient in [PlayerId(1), PlayerId(2)] {
                let native = native.semantic_reference_graph(recipient).unwrap();
                let root = root.semantic_reference_graph(recipient).unwrap();
                assert!(native.stack.is_empty() && root.stack.is_empty());
                assert_eq!(native.players, root.players);
                assert_eq!(native.battlefield.len(), root.battlefield.len());
            }
        }
    }
}

fn settle(engine: &mut MagicEngine) {
    for next in 1_000..1_002 {
        let player = engine
            .project(PlayerId(1))
            .priority
            .holder
            .expect("priority");
        let outcome = engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(next),
                actor: ActorId(u64::from(player.0)),
                player,
                base_revision: engine.state().revision(),
                origin: CommandOrigin::Player,
            },
            MagicCommand::PassPriority,
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
}

fn exemplars_agree_through_player_views() {
    let cases = [
        (
            include_str!("../../../compliance/cases/sets/DKA/ghoultree.mtg"),
            include_str!("../../../compliance/cases/sets/DKA/ghoultree.check"),
        ),
        (
            include_str!("../../../compliance/cases/sets/DMU/writhing-necromass.mtg"),
            include_str!("../../../compliance/cases/sets/DMU/writhing-necromass.check"),
        ),
    ];
    let oracle = include_str!("../../../fixtures/cards/graveyard-cost-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<vizier_content_magic::CardSource>>();
    let sources = cases
        .iter()
        .map(|(source, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &oracle).unwrap();
    for (source, check) in cases {
        let mut observations = Vec::new();
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let native_source = source.replace(", \"boundary:recipient-root-order\"", "");
            let executed = match path {
                crate::ExecutionPath::Native => native_source.as_str(),
                crate::ExecutionPath::PlayerView => source,
            };
            let result = run(executed.as_bytes(), "graveyard-cost-exemplar", path);
            let output = String::from_utf8(result.output).unwrap();
            assert_eq!(result.code, 0, "{path:?}: {output}");
            for fact in check.lines().filter(|line| line.contains(" = ")) {
                assert!(
                    output.lines().any(|line| line == fact),
                    "{path:?}: missing {fact}: {output}"
                );
            }
            observations.push(output);
        }
        assert_eq!(observations[0], observations[1]);
    }
}

fn current_cards_refuses_only_after_the_graveyard_changes() {
    let source =
        include_str!("../../../compliance/cases/foundation/graveyard-cost/current-cards.mtg");
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "Ghoultree",
        "Devoted Hero",
        "Disentomb",
    ])
    .unwrap();
    let parsed = crate::parse_input(source, "graveyard-cost-current-cards").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let mut prefix = crate::elaborate_input(parsed, &pack).unwrap();
    prefix.actions.pop();
    for path in [
        crate::ExecutionPath::Native,
        crate::ExecutionPath::PlayerView,
    ] {
        let mut input = prefix.clone();
        if matches!(path, crate::ExecutionPath::Native) {
            input
                .header
                .as_mut()
                .unwrap()
                .tags
                .retain(|tag| tag != "boundary:recipient-root-order");
        }
        let result = crate::execute_fixture_with_path(
            crate::build_fixture(&input, pack.clone()).unwrap(),
            &input,
            path,
        )
        .unwrap();
        assert_eq!(
            result.report.category,
            crate::CaseCategory::Legal,
            "{path:?}: {:?}",
            result.report
        );
        assert!(result.report.replay_checked);
    }
}
