//! Oracle compilation, eligibility observation, replay and both recipient roots.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use prost::Message;

fn run_case(source: &str, expected: &str) {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| CasePackCompiler::for_named_cards(&[]).unwrap());
    run_using(compiler, source, expected);
}

pub(crate) fn run_using(compiler: &CasePackCompiler, source: &str, expected: &str) {
    let parsed = parse_input(source, "commander-foundation.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut observations = Vec::new();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let executed =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &input, path)
                .unwrap_or_else(|error| panic!("{source}\n{path:?}: {error}"));
        assert_eq!(
            executed.report.category,
            if expected.starts_with("illegal;") {
                CaseCategory::Illegal
            } else {
                CaseCategory::Legal
            },
            "{path:?}: {:?}",
            executed.report
        );
        if !expected.starts_with("illegal;") {
            assert!(executed.report.replay_checked);
        }
        let observation = observe(&executed, &input).unwrap();
        let decoded = vizier_protocol::vizier::test::compliance::v1::ComplianceObservation::decode(
            observation.encode_to_vec().as_slice(),
        )
        .unwrap();
        assert_eq!(decoded, observation);
        let text = serialize_observation(&decoded).unwrap();
        for assertion in expected
            .lines()
            .filter(|line| !line.is_empty() && *line != "legal;" && *line != "illegal;")
        {
            if let Some(field) = assertion.strip_suffix(" = absent;") {
                let prefix = format!("{field} = ");
                assert!(
                    !text.lines().any(|line| line.starts_with(&prefix)),
                    "{path:?}: expected {field} to be absent\n{text}"
                );
                continue;
            }
            assert!(
                text.lines().any(|line| line == assertion),
                "{path:?}: missing {assertion}\n{text}"
            );
        }
        observations.push(text);
    }
    assert_eq!(observations[0], observations[1]);
}

pub(crate) fn permissions_and_near_misses_roundtrip_for_both_recipients() {
    for (source, expected) in [
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/commander-named-permission.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/05-effects/commander-named-permission.check"
            ),
        ),
        (
            include_str!("testdata/commander-this-card-permission-original.mtg"),
            include_str!("testdata/commander-this-card-permission-original.check"),
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/commander-no-permission.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/05-effects/commander-no-permission.check"
            ),
        ),
    ] {
        run_case(source, expected);
    }
}

pub(crate) fn colored_draws_use_the_same_recipient_selection_and_draw_proposal() {
    for (source, expected) in [
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/draw-controlled-colored-creatures.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/05-effects/draw-controlled-colored-creatures.check"
            ),
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/draw-controlled-colored-creatures-zero.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/05-effects/draw-controlled-colored-creatures-zero.check"
            ),
        ),
        (
            include_str!("testdata/draw-controlled-white-creatures-original.mtg"),
            include_str!("testdata/draw-controlled-white-creatures-original.check"),
        ),
        (
            include_str!("testdata/draw-controlled-blue-creatures-original.mtg"),
            include_str!("testdata/draw-controlled-blue-creatures-original.check"),
        ),
        (
            include_str!("testdata/draw-controlled-black-creatures-original.mtg"),
            include_str!("testdata/draw-controlled-black-creatures-original.check"),
        ),
        (
            include_str!("testdata/draw-controlled-red-creatures-original.mtg"),
            include_str!("testdata/draw-controlled-red-creatures-original.check"),
        ),
    ] {
        run_case(source, expected);
    }
}

pub(crate) fn freyalise_all_clauses_execute_through_both_recipient_roots() {
    let source = serde_json::from_str(include_str!(
        "../../../fixtures/cards/commander-exemplar.jsonl"
    ))
    .unwrap();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &[
            "Freyalise, Llanowar's Fury",
            "Forest",
            "Island",
            "Mountain",
            "Grizzly Bears",
            "Maraleaf Pixie",
            "Fugitive Wizard",
            "Transguild Courier",
            "Bad Moon",
            "Fervor",
            "Elvish Visionary",
            "Urza's Bauble",
            "Boomerang",
        ],
        &[source],
    )
    .unwrap();
    run_using(
        &compiler,
        include_str!("../../../compliance/cases/sets/C14/freyalise-llanowar-s-fury.mtg"),
        include_str!("../../../compliance/cases/sets/C14/freyalise-llanowar-s-fury.check"),
    );
}

#[test]
fn commander_history_native_and_recipient_root() {
    use crate::player_view_sequence_tests::{checkpoint, rebuild, submit};
    use vizier_magic::MagicCommand;
    use vizier_magic::state::{GameInt, ObjectRole, ZoneKind, commander::COMMANDER_TAX_RULE};
    const CAST: &str =
        include_str!("../../../compliance/cases/foundation/commander/cast-from-command.mtg");
    const COMBAT: &str =
        include_str!("../../../compliance/cases/foundation/commander/damage-threshold.mtg");
    let compiler = CasePackCompiler::for_named_cards(&["Mountain", "Wastes"]).unwrap();
    run_using(
        &compiler,
        CAST,
        include_str!("../../../compliance/cases/foundation/commander/cast-from-command.check"),
    );
    run_using(
        &compiler,
        COMBAT,
        include_str!("../../../compliance/cases/foundation/commander/damage-threshold.check"),
    );
    for cast in ["A cast $ordinary;", "A cast $foreign;"] {
        let source = CAST.replace("A cast $leader;", cast);
        let parsed = parse_input(&source, "forbidden-command-cast.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let fixture = build_fixture(&input, pack).unwrap();
        let native =
            execute_fixture_with_path(fixture.clone(), &input, ExecutionPath::Native).unwrap();
        assert_eq!(native.report.category, CaseCategory::Illegal);
        let rejection = execute_fixture_with_path(fixture, &input, ExecutionPath::PlayerView)
            .err()
            .expect("recipient refuses the unavailable cast");
        assert_eq!(
            rejection.kind(),
            crate::ComplianceErrorKind::RecipientRejected
        );
    }
    run_using(
        &compiler,
        &COMBAT.replace("\"+1/+1\": 12", "\"+1/+1\": 11"),
        "legal;\nB.life = 20;\nB.participation = playing;\n",
    );
    run_using(
        &compiler,
        &COMBAT.replace("    commander = A;\n", ""),
        "legal;\nB.life = 19;\nB.participation = playing;\n",
    );

    let with_tax_mana = CAST.replace("colorless: 4", "colorless: 6");
    let parsed = parse_input(&with_tax_mana, "commander-cast.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack.clone()).unwrap();
    let caster = fixture.players["A"];
    let damaged = fixture.players["B"];
    let mut graph = fixture.engine.semantic_reference_graph(caster).unwrap();
    let row = graph
        .commanders
        .iter_mut()
        .find(|row| row.player == caster)
        .unwrap();
    row.command_casts.insert(caster, 1);
    row.combat_damage.insert(damaged, GameInt::new(7));
    let mut root = rebuild(&fixture.engine, &graph).unwrap();
    let context = root.state().active_flow_context().unwrap();
    let command = context.location(ZoneKind::Command, None).unwrap();
    let leader = context
        .objects_in(command)
        .unwrap()
        .iter()
        .copied()
        .find(|&object| {
            vizier_magic::state::commander::commanders(root.state(), object) == [caster]
        })
        .unwrap();
    submit(
        &mut root,
        caster,
        MagicCommand::CastSpell { object: leader },
    );
    let payment_graph = root.semantic_reference_graph(caster).unwrap();
    root = rebuild(&root, &payment_graph).unwrap();
    let pending = root.pending_payment().unwrap();
    submit(
        &mut root,
        caster,
        MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: vizier_magic::ManaPaymentChoice::Pay(vizier_magic::PaymentSelection {
                floating: vec![0, 1, 1, 1, 1, 1, 1],
                ..Default::default()
            }),
        },
    );
    let spell = root
        .state()
        .objects()
        .iter()
        .find_map(|(_, object)| match &object.role {
            ObjectRole::Spell(spell) => Some(spell),
            ObjectRole::ZoneCard
            | ObjectRole::Permanent(_)
            | ObjectRole::StackAbility(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. } => None,
        })
        .unwrap();
    assert_eq!(
        spell.cost.increases,
        [vizier_magic::state::CostAdjustment {
            source: vizier_magic::state::RulesSource::Rule(COMMANDER_TAX_RULE),
            amount: GameInt::new(2),
        }]
    );
    let restored = checkpoint(&root);
    let snapshot = vizier_magic_wire::encode_snapshot_bytes(root.state());
    assert_eq!(
        vizier_magic_wire::decode_snapshot_bytes(&snapshot, root.card_pack()).unwrap(),
        *root.state()
    );
    for viewer in root.players() {
        let graph = root.semantic_reference_graph(viewer).unwrap();
        let row = graph
            .commanders
            .iter()
            .find(|row| row.player == caster)
            .unwrap();
        assert_eq!(row.command_casts[&caster], 2);
        assert_eq!(row.combat_damage[&damaged], GameInt::new(7));
        assert_eq!(restored.semantic_reference_graph(viewer).unwrap(), graph);
        assert_eq!(
            rebuild(&root, &graph)
                .unwrap()
                .semantic_reference_graph(viewer)
                .unwrap(),
            graph
        );
    }
}

#[test]
fn hidden_commander_history_fences_reconstruction_and_preserves_player_view() {
    use vizier_core::{Hash256, MatchId};
    use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
    use vizier_magic::{
        MagicEngine, SemanticLocation, SemanticRegionHandle, SemanticRootHypothesis,
        SimulationError, ViewerProjection,
    };
    let source = include_str!("../../../compliance/cases/foundation/commander/damage-threshold.mtg")
        .replace("\"+1/+1\": 12", "\"+1/+1\": 11")
        .replace("state {", "state {\n  card oracle \"b2c6aa39-2d2a-459c-a555-fb48ba993373\" as $a_island_1 { owner = A; controller = A; zone = battlefield; }\n  card oracle \"837182db-1bf3-4a2c-bd01-1af9d9873561\" as $unsummon { owner = A; zone = hand; }")
        .replace("B block [];", "B block [];\n  A pass priority;\n  B pass priority;\n  A cast $unsummon targeting $leader;\n  A choose for $unsummon choice 0 = [];");
    // The owner declines the command zone (rule 903.9b), so the commander is
    // hidden in a hand.
    for added in [
        "\"+1/+1\": 11",
        "$a_island_1",
        "targeting $leader",
        "for $unsummon choice 0 = []",
    ] {
        assert!(source.contains(added), "missing {added}\n{source}");
    }
    let parsed = parse_input(&source, "concealed-commander.mtg").unwrap();
    let compiler = CasePackCompiler::for_named_cards(&[]).unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let owner = fixture.players["A"];
    let other = fixture.players["B"];
    let executed = crate::execute_fixture(fixture, &input).unwrap();
    assert_eq!(executed.report.category, CaseCategory::Legal);
    let engine = executed.fixture.engine;
    let owner_graph = engine.semantic_reference_graph(owner).unwrap();
    assert!(!owner_graph.commander_history_incomplete);
    assert_eq!(owner_graph.commanders[0].combat_damage[&other].get(), 20);
    let other_graph = engine.semantic_reference_graph(other).unwrap();
    assert!(other_graph.commander_history_incomplete);
    assert!(other_graph.commanders.is_empty());
    let mut hypothesis = SemanticRootHypothesis {
        rights: engine.recipient_hidden_rights(other).unwrap(),
        ..Default::default()
    };
    for player in engine.players() {
        let (library, hand) = engine.hidden_zone_cards(player);
        hypothesis.libraries.insert(player, library);
        hypothesis.hands.insert(player, hand);
    }
    assert!(matches!(
        MagicEngine::from_semantic_graph(
            MatchId([93; 16]),
            [17; 32],
            engine.card_pack().clone(),
            &other_graph,
            &hypothesis,
        ),
        Err(SimulationError::IncompleteKnowledge)
    ));

    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: other,
            rules: engine.card_pack().ruleset().hash(),
            content: engine.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let view = engine
        .player_view(
            &mut ViewerProjection::for_player_view(other, 7),
            cursor,
            |player, kind| {
                Some(SemanticLocation {
                    region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            },
        )
        .unwrap();
    let bytes = vizier_magic_wire::encode_player_view(&view).unwrap();
    let decoded = vizier_magic_wire::decode_player_view(&bytes, engine.card_pack()).unwrap();
    assert_eq!(decoded, view);
}

#[test]
fn commander_return_and_decline_match_native_and_player_view() {
    const RECAST: &str =
        include_str!("../../../compliance/cases/foundation/commander/return-and-recast.mtg");
    const DECLINE: &str =
        include_str!("../../../compliance/cases/foundation/commander/declined-return.mtg");
    let compiler = CasePackCompiler::for_named_cards(&["Mountain"]).unwrap();
    run_using(
        &compiler,
        RECAST,
        include_str!("../../../compliance/cases/foundation/commander/return-and-recast.check"),
    );
    run_using(
        &compiler,
        DECLINE,
        include_str!("../../../compliance/cases/foundation/commander/declined-return.check"),
    );
    let parsed = parse_input(RECAST, "commander-return-and-recast.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let caster = fixture.players["A"];
    let damaged = fixture.players["B"];
    let executed = crate::execute_fixture(fixture, &input).unwrap();
    assert_eq!(executed.report.category, CaseCategory::Legal);
    for viewer in executed.fixture.engine.players() {
        let graph = executed
            .fixture
            .engine
            .semantic_reference_graph(viewer)
            .unwrap();
        assert_eq!(graph.commanders[0].command_casts[&caster], 2);
        assert_eq!(graph.commanders[0].combat_damage[&damaged].get(), 2);
    }
}
