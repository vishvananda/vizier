//! Recipient impact: Virtuous composes the existing attached-token action and
//! shared `ScaleCharacteristics` effect. Magic owns the live enchantment count
//! and per-creature enchanted-combat observation subject. These positive and
//! negative foundation fixtures exercise both serialized recipient views and
//! issued target/action handles; independent roots cover initial, cast, target
//! choice, zone-change and resolution boundaries. Local evidence does not
//! certify a separately pinned integration checkout. At private target/order
//! choices, the authority rebuilds an executable root; the other recipient
//! retains the public wait and must refuse executable-root admission.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Act of Treason",
            "Armored Warhorse",
            "Boomerang",
            "Ellivere of the Wild Court",
            "Expedite",
            "Flight",
            "Prodigal Sorcerer",
            "Urza's Bauble",
        ])
        .unwrap()
    })
}

fn compare(source: &str, expected: &str, compiler: &CasePackCompiler) {
    let parsed = parse_input(source, "virtuous-role.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let legal = expected.starts_with("legal;");
    let mut observations = Vec::new();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let executed = match execute_fixture_with_path(
            build_fixture(&input, pack.clone()).unwrap(),
            &input,
            path,
        ) {
            Ok(executed) => executed,
            Err(error) => {
                assert!(
                    !legal && path == ExecutionPath::PlayerView,
                    "{path:?}: {error}"
                );
                assert_eq!(
                    error.kind(),
                    crate::ComplianceErrorKind::RecipientRejected,
                    "{error}"
                );
                continue;
            }
        };
        assert_eq!(
            executed.report.category,
            if legal {
                CaseCategory::Legal
            } else {
                CaseCategory::Illegal
            },
            "{path:?}: {:?}",
            executed.report
        );
        if legal {
            assert!(executed.report.replay_checked);
            let observation = serialize_observation(&observe(&executed, &input).unwrap()).unwrap();
            for assertion in expected
                .lines()
                .filter(|line| !line.is_empty() && *line != "legal;")
            {
                assert!(
                    observation.lines().any(|line| line == assertion),
                    "{path:?}: missing {assertion}\n{observation}"
                );
            }
            observations.push(observation);
        }
    }
    if legal {
        assert_eq!(observations[0], observations[1]);
    }
}

macro_rules! case {
    ($test:ident, $slug:literal) => {
        pub(crate) fn $test() {
            compare(
                include_str!(concat!(
                    "../../../compliance/cases/foundation/role-virtuous/",
                    $slug,
                    ".mtg"
                )),
                include_str!(concat!(
                    "../../../compliance/cases/foundation/role-virtuous/",
                    $slug,
                    ".check"
                )),
                compiler(),
            );
        }
    };
}
case!(
    scaling_and_near_misses_agree_through_player_views,
    "scaling-and-near-misses"
);
case!(live_count_agrees_through_player_views, "live-count");
case!(
    role_replacement_agrees_through_player_views,
    "role-replacement"
);
case!(
    entry_and_attack_agree_through_player_views,
    "entry-and-attack"
);
case!(reject_self_agrees_through_player_views, "reject-self");
case!(
    reject_opponent_agrees_through_player_views,
    "reject-opponent"
);
case!(
    draw_per_creature_agrees_through_player_views,
    "draw-per-creature"
);
case!(
    noncombat_near_miss_agrees_through_player_views,
    "noncombat-near-miss"
);

case!(opponent_aura_agrees_through_player_views, "opponent-aura");
case!(
    opponent_hit_near_miss_agrees_through_player_views,
    "opponent-hit-near-miss"
);

pub(crate) fn entry_target_and_resolution_rebuild_for_both_recipients() {
    roots(include_str!(
        "../../../compliance/cases/foundation/role-virtuous/entry-and-attack.mtg"
    ));
}

pub(crate) fn damage_order_and_draws_rebuild_for_both_recipients() {
    roots(include_str!(
        "../../../compliance/cases/foundation/role-virtuous/draw-per-creature.mtg"
    ));
}

fn roots(source: &str) {
    let parsed = parse_input(source, "virtuous-roots.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    for prefix in 0..=input.actions.len() {
        let fixture = build_fixture(&input, pack.clone()).unwrap();
        let engine = crate::execute::prefix_test_support::native_prefix(fixture, &input, prefix)
            .unwrap()
            .engine;
        let restored = crate::player_view_sequence_tests::checkpoint(&engine);
        for recipient in engine.players() {
            let graph = engine.semantic_reference_graph(recipient).unwrap();
            let decoded = vizier_magic_wire::decode_reference_graph(
                &vizier_magic_wire::encode_reference_graph(&graph).unwrap(),
                engine.card_pack(),
            )
            .unwrap();
            assert_eq!(decoded, graph);
            let mut hypothesis =
                crate::player_view_retained_cost_tests::roots::truth(&engine, &graph);
            for fact in &graph.rules_history {
                if let vizier_magic::state::HistoryFactKind::Drew {
                    player,
                    card: None,
                    ordinal,
                } = fact.kind
                    && player != recipient
                {
                    let slot = usize::try_from(ordinal - 1).unwrap();
                    assert!(slot < hypothesis.hands[&player].len());
                    hypothesis
                        .drawn_hand_slots
                        .entry(player)
                        .or_default()
                        .insert(ordinal, u32::try_from(slot).unwrap());
                }
            }
            let root = vizier_magic::MagicEngine::from_semantic_graph(
                vizier_core::MatchId([247; 16]),
                [247; 32],
                engine.card_pack().clone(),
                &decoded,
                &hypothesis,
            );
            if graph.pending
                && graph
                    .decision_control
                    .is_some_and(|control| control.authority != recipient)
            {
                // An opposing private wait has no permitted continuation to execute.
                assert!(graph.pending_targets.is_none());
                assert!(graph.pending_trigger_order.is_none());
                assert!(matches!(
                    root,
                    Err(vizier_magic::SimulationError::IncompleteKnowledge)
                ));
                assert_eq!(restored.semantic_reference_graph(recipient).unwrap(), graph);
                continue;
            }
            let rebuilt = root.unwrap_or_else(|e| panic!("prefix {prefix}, {recipient:?}: {e:?}"));
            assert_eq!(rebuilt.semantic_reference_graph(recipient).unwrap(), graph);
            assert_eq!(restored.semantic_reference_graph(recipient).unwrap(), graph);
        }
    }
}

pub(crate) fn ellivere_exemplar_agrees_through_player_views() {
    let compiler = CasePackCompiler::for_oracle_sources(include_str!(
        "../../../fixtures/cards/foundation-virtuous-role.jsonl"
    ))
    .unwrap();
    compare(
        include_str!("../../../compliance/cases/sets/WOC/ellivere-of-the-wild-court.mtg"),
        include_str!("../../../compliance/cases/sets/WOC/ellivere-of-the-wild-court.check"),
        &compiler,
    );
}

pub(crate) fn assert_counting() {
    scaling_and_near_misses_agree_through_player_views();
    live_count_agrees_through_player_views();
    role_replacement_agrees_through_player_views();
}

pub(crate) fn assert_targets() {
    reject_self_agrees_through_player_views();
    reject_opponent_agrees_through_player_views();
}

pub(crate) fn assert_entry_attack() {
    entry_and_attack_agree_through_player_views();
    opponent_aura_agrees_through_player_views();
}

pub(crate) fn assert_combat_draw() {
    draw_per_creature_agrees_through_player_views();
    opponent_hit_near_miss_agrees_through_player_views();
}

pub(crate) fn assert_noncombat() {
    noncombat_near_miss_agrees_through_player_views();
}

pub(crate) fn assert_exemplar() {
    ellivere_exemplar_agrees_through_player_views();
}
