//! One cost owner, exercised through native execution and both recipient views.
//! Base: 3c0d84d920e73446012e11f0e3417f3844207ba0. Magic's conditional mana
//! restriction reuses the shared cost-adjustment procedure and existing target,
//! payment and provenance representations. These cases cover initial views,
//! issued casting/payment, refusal, resolution and independent paid-cost roots.
//! This proves this checkout; unified integration admission remains unverified.
use crate::CasePackCompiler;

fn run_cases(compiler: &CasePackCompiler, cases: &[(&str, &str)]) {
    for (source, expected) in cases {
        if expected.starts_with("illegal;") {
            run_refusal(compiler, source);
        } else {
            crate::commander_foundation_tests::run_using(compiler, source, expected);
        }
    }
}

fn run_refusal(compiler: &CasePackCompiler, source: &str) {
    use crate::{
        CaseCategory, ComplianceErrorKind, ExecutionPath, build_fixture, elaborate_input,
        execute_fixture_with_path, parse_input,
    };
    let parsed = parse_input(source, "discount-refusal.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    assert_eq!(input.actions.len(), 1);
    let native = execute_fixture_with_path(
        build_fixture(&input, pack.clone()).unwrap(),
        &input,
        ExecutionPath::Native,
    )
    .unwrap();
    assert_eq!(
        native.report.category,
        CaseCategory::Illegal,
        "{source}\n{:?}",
        native.report
    );
    // Prove recipient initialization separately, so an export/knowledge fault
    // cannot masquerade as the expected refusal of the one attempted cast.
    let mut prefix = input.clone();
    prefix.actions.clear();
    let initial = execute_fixture_with_path(
        build_fixture(&input, pack.clone()).unwrap(),
        &prefix,
        ExecutionPath::PlayerView,
    )
    .unwrap();
    assert_eq!(initial.report.category, CaseCategory::Legal);
    match execute_fixture_with_path(
        build_fixture(&input, pack).unwrap(),
        &input,
        ExecutionPath::PlayerView,
    ) {
        Ok(result) => assert_eq!(
            result.report.category,
            CaseCategory::Illegal,
            "{source}\n{:?}",
            result.report
        ),
        Err(error) => {
            assert_eq!(
                error.kind(),
                ComplianceErrorKind::RecipientRejected,
                "{source}\n{error}"
            );
            let message = error.to_string();
            assert!(
                message
                    .starts_with("PlayerView action binding: InvalidAction; intent=Some(CastSpell")
                    || message
                        == "PlayerView autotap has no payment: nodes=0, candidates=0, truncated=false",
                "{source}\n{error}"
            );
        }
    }
}

#[test]
fn reductions_and_refusals_agree_through_both_recipient_views() {
    let compiler = CasePackCompiler::new().unwrap();
    run_cases(
        &compiler,
        &[
            (
                include_str!(
                    "../../../compliance/cases/foundation/04-mana/self-target-discount-colored-still-required.mtg"
                ),
                include_str!(
                    "../../../compliance/cases/foundation/04-mana/self-target-discount-colored-still-required.check"
                ),
            ),
            (
                include_str!(
                    "../../../compliance/cases/foundation/04-mana/self-target-discount-generic-floor.mtg"
                ),
                include_str!(
                    "../../../compliance/cases/foundation/04-mana/self-target-discount-generic-floor.check"
                ),
            ),
            (
                include_str!("testdata/self-target-discount-colored-still-required-original.mtg"),
                include_str!(
                    "../../../compliance/cases/foundation/04-mana/self-target-discount-colored-still-required.check"
                ),
            ),
            (
                include_str!("testdata/self-target-discount-generic-floor-original.mtg"),
                include_str!(
                    "../../../compliance/cases/foundation/04-mana/self-target-discount-generic-floor.check"
                ),
            ),
            (
                include_str!(
                    "../../../compliance/cases/foundation/04-mana/self-target-discount-tapped-artifact-no-discount.mtg"
                ),
                include_str!(
                    "../../../compliance/cases/foundation/04-mana/self-target-discount-tapped-artifact-no-discount.check"
                ),
            ),
            (
                include_str!(
                    "../../../compliance/cases/foundation/04-mana/self-target-discount-tapped-insufficient.mtg"
                ),
                include_str!(
                    "../../../compliance/cases/foundation/04-mana/self-target-discount-tapped-insufficient.check"
                ),
            ),
            (
                include_str!(
                    "../../../compliance/cases/foundation/04-mana/self-target-discount-tapped-three-destroy.mtg"
                ),
                include_str!(
                    "../../../compliance/cases/foundation/04-mana/self-target-discount-tapped-three-destroy.check"
                ),
            ),
            (
                include_str!(
                    "../../../compliance/cases/foundation/04-mana/self-target-discount-tapped-three-exile.mtg"
                ),
                include_str!(
                    "../../../compliance/cases/foundation/04-mana/self-target-discount-tapped-three-exile.check"
                ),
            ),
            (
                include_str!(
                    "../../../compliance/cases/foundation/04-mana/self-target-discount-tapped-two-exile.mtg"
                ),
                include_str!(
                    "../../../compliance/cases/foundation/04-mana/self-target-discount-tapped-two-exile.check"
                ),
            ),
            (
                include_str!(
                    "../../../compliance/cases/foundation/04-mana/self-target-discount-untapped-full-price.mtg"
                ),
                include_str!(
                    "../../../compliance/cases/foundation/04-mana/self-target-discount-untapped-full-price.check"
                ),
            ),
            (
                include_str!(
                    "../../../compliance/cases/foundation/04-mana/self-target-discount-untapped-no-discount.mtg"
                ),
                include_str!(
                    "../../../compliance/cases/foundation/04-mana/self-target-discount-untapped-no-discount.check"
                ),
            ),
        ],
    );
}

#[test]
fn canonical_exemplars_agree_through_both_recipient_views() {
    let sources = include_str!("../../../fixtures/cards/tapped-target-cost-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &[
            "Banish from Edoras",
            "Quicksand Whirlpool",
            "Hawkeye's Shot",
            "Seized from Slumber",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ],
        &sources,
    )
    .unwrap();
    run_cases(
        &compiler,
        &[
            (
                include_str!("../../../compliance/cases/sets/LTR/banish-from-edoras.mtg"),
                include_str!("../../../compliance/cases/sets/LTR/banish-from-edoras.check"),
            ),
            (
                include_str!("../../../compliance/cases/sets/LCI/quicksand-whirlpool.mtg"),
                include_str!("../../../compliance/cases/sets/LCI/quicksand-whirlpool.check"),
            ),
            (
                include_str!("../../../compliance/cases/sets/MSC/hawkeye-s-shot.mtg"),
                include_str!("../../../compliance/cases/sets/MSC/hawkeye-s-shot.check"),
            ),
            (
                include_str!("../../../compliance/cases/sets/DSK/seized-from-slumber.mtg"),
                include_str!("../../../compliance/cases/sets/DSK/seized-from-slumber.check"),
            ),
        ],
    );
}

#[test]
fn locked_discount_roundtrips_and_resolves_from_each_independent_recipient_root() {
    use crate::player_view_retained_cost_tests::roots::{held_case, truth};
    use vizier_core::{MatchId, PlayerId};
    use vizier_magic::MagicEngine;
    use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

    let held = held_case(include_str!(
        "testdata/self-target-discount-tapped-two-exile-original.mtg"
    ));
    let restored = MagicEngine::from_serialization_record(
        held.card_pack().clone(),
        held.serialization_record(),
    )
    .unwrap();
    assert_eq!(restored.serialization_record(), held.serialization_record());
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = held.semantic_reference_graph(viewer).unwrap();
        let decoded =
            decode_reference_graph(&encode_reference_graph(&graph).unwrap(), held.card_pack())
                .unwrap();
        assert_eq!(decoded, graph);
        let paid = graph.stack[0].references.paid_cost.as_ref().unwrap();
        let locked = paid.locked.as_ref().unwrap();
        assert_eq!(locked.reductions.len(), 1);
        assert_eq!(locked.reductions[0].amount, 2.into());
        let mut rebuilt = MagicEngine::from_semantic_graph(
            MatchId([186; 16]),
            [186; 32],
            held.card_pack().clone(),
            &decoded,
            &truth(&held, &graph),
        )
        .unwrap();
        assert_eq!(
            rebuilt.semantic_reference_graph(viewer).unwrap().stack[0].references,
            graph.stack[0].references
        );
        let mut native = held.clone();
        settle(&mut native);
        settle(&mut rebuilt);
        for recipient in [PlayerId(1), PlayerId(2)] {
            let native = native.semantic_reference_graph(recipient).unwrap();
            let rebuilt = rebuilt.semantic_reference_graph(recipient).unwrap();
            assert!(native.stack.is_empty() && rebuilt.stack.is_empty());
            assert_eq!(native.players, rebuilt.players);
            assert_eq!(native.battlefield.len(), 1);
            assert_eq!(rebuilt.battlefield.len(), 1);
            assert_eq!(
                native
                    .zones
                    .iter()
                    .map(|z| z.cards.len())
                    .collect::<Vec<_>>(),
                rebuilt
                    .zones
                    .iter()
                    .map(|z| z.cards.len())
                    .collect::<Vec<_>>()
            );
        }
    }
}

fn settle(engine: &mut vizier_magic::MagicEngine) {
    use vizier_core::{ActorId, ClientCommandId, PlayerId};
    use vizier_magic::{CommandOrigin, MagicCommand, MagicCommandMeta, MagicOutcome};
    for next in 1_000..1_002 {
        let player = engine.project(PlayerId(1)).priority.holder.unwrap();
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
