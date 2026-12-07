//! Recipient impact: Afflict composes `BecomesBlocked`, `DefendingPlayer` captures
//! and `LifeChange` proposals. Paired cases cover both recipients; roots cover
//! initial state, trigger capture, source departure and resolution. No new wire
//! representation or payment action is introduced. The Oracle owner is
//! `compiler_triggers::afflict`; combat capture uses the existing source-combat
//! observer. Positive proof: `foundation.combat.afflict_becomes_blocked`;
//! negative proof: `foundation.combat.afflict_unblocked_near_miss` and
//! `foundation.combat.afflict_blocking_near_miss`.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input,
};

#[path = "afflict_root_tests.rs"]
pub(crate) mod roots;

pub(crate) fn afflict_foundations_and_exemplars_agree_through_player_view() {
    let cases = [
        ("foundation/03-combat/afflict-becomes-blocked", 0),
        ("foundation/03-combat/afflict-multiple-blockers", 0),
        ("foundation/03-combat/afflict-unblocked-near-miss", 0),
        ("foundation/03-combat/afflict-blocking-near-miss", 0),
        ("foundation/03-combat/afflict-source-leaves", 0),
        ("foundation/03-combat/afflict-loss-not-damage", 0),
        ("sets/HOU/khenra-eternal", 0),
        ("sets/HOU/spellweaver-eternal", 0),
        ("sets/HOU/manticore-eternal", 0),
        ("sets/HOU/frontline-devastator", 0),
    ];
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let sources = cases
        .iter()
        .map(|(case, _)| std::fs::read(root.join(format!("compliance/cases/{case}.mtg"))).unwrap())
        .collect::<Vec<_>>();
    let borrowed = sources.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&borrowed, &oracle()).unwrap();
    for ((case, code), source) in cases.iter().zip(&sources) {
        let native = run(source, case, crate::ExecutionPath::Native);
        let recipient = run(source, case, crate::ExecutionPath::PlayerView);
        assert_eq!(
            native.code,
            *code,
            "{case}: {}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(
            recipient.code,
            *code,
            "{case}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(native.output, recipient.output, "{case}");
        let expected =
            std::fs::read_to_string(root.join(format!("compliance/cases/{case}.check"))).unwrap();
        let observed = String::from_utf8(native.output).unwrap();
        for fact in expected.lines().filter(|fact| !fact.is_empty()) {
            assert!(
                observed.lines().any(|line| line == fact),
                "{case}: missing {fact}:\n{observed}"
            );
        }
    }
}

#[test]
fn hypothetical_afflict_zero_and_independent_instances_agree_on_both_paths() {
    let cases = [
        (
            "afflict-zero",
            include_str!("testdata/afflict-hypothetical-zero.mtg"),
            include_str!("testdata/afflict-hypothetical-zero.check"),
        ),
        (
            "afflict-independent-instances",
            include_str!("testdata/afflict-hypothetical-independent-instances.mtg"),
            include_str!("testdata/afflict-hypothetical-independent-instances.check"),
        ),
    ];
    let sources = cases
        .iter()
        .map(|(_, source, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &oracle()).unwrap();
    for (name, source, expected) in cases {
        let native = run(source.as_bytes(), name, crate::ExecutionPath::Native);
        let recipient = run(source.as_bytes(), name, crate::ExecutionPath::PlayerView);
        assert_eq!(
            native.code,
            0,
            "{name}: {}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(
            recipient.code,
            0,
            "{name}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(native.output, recipient.output, "{name}");
        let observed = String::from_utf8(native.output).unwrap();
        for fact in expected.lines().filter(|fact| !fact.is_empty()) {
            assert!(
                observed.lines().any(|line| line == fact),
                "{name}: missing {fact}:\n{observed}"
            );
        }
    }
}

fn oracle() -> Vec<vizier_content_magic::CardSource> {
    include_str!("../../../fixtures/cards/afflict-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

const MANTICORE: &str = include_str!("../../../compliance/cases/sets/HOU/manticore-eternal.mtg");

pub(crate) fn manticore_must_attack_when_able_but_not_when_tapped_or_new() {
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &[
            "Manticore Eternal",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ],
        &oracle(),
    )
    .unwrap();
    let header = MANTICORE.split_once("actions {").unwrap().0;
    let omitted = format!("{header}actions {{ A attack [] at B hold; }}");
    for (source, category) in [
        (omitted.clone(), CaseCategory::Illegal),
        (
            omitted.replace(
                "zone = battlefield; controlled_since",
                "zone = battlefield; tapped = true; controlled_since",
            ),
            CaseCategory::Legal,
        ),
        (
            omitted
                .replace(
                    "zone = battlefield; controlled_since = before_current_turn;",
                    "zone = hand;",
                )
                .replace("state {", "state { mana A = { red: 2, colorless: 3 };")
                .replace("actions { A attack", "actions { A cast $subject; A attack"),
            CaseCategory::Legal,
        ),
    ] {
        let parsed = parse_input(&source, "manticore-attack.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let executed = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
        assert_eq!(
            executed.report.category, category,
            "{source}\n{:?}",
            executed.report
        );
        assert_eq!(executed.report.outcomes.len(), input.actions.len());
    }
}

pub(crate) fn exemplar_prowess_and_activated_pump_expire_at_end_of_turn() {
    let compiler = CasePackCompiler::for_oracle_sources(include_str!(
        "../../../fixtures/cards/afflict-exemplars.jsonl"
    ))
    .unwrap();
    for (source, boosted, printed) in [
        (
            include_str!("../../../compliance/cases/sets/HOU/spellweaver-eternal.mtg"),
            (3, 2),
            (2, 1),
        ),
        (
            include_str!("../../../compliance/cases/sets/HOU/frontline-devastator.mtg"),
            (5, 3),
            (3, 3),
        ),
    ] {
        let parsed = parse_input(source, "afflict-exemplar-duration.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let executed = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
        assert_eq!(executed.report.category, CaseCategory::Legal);
        let aliases = crate::observe::live_aliases(&executed.fixture.engine, &executed.lineages);
        let subject = aliases["subject"];
        let mut engine = executed.fixture.engine;
        let stats = |engine: &vizier_magic::MagicEngine| {
            let current = engine.current_characteristics(subject).unwrap();
            (
                current.power.unwrap().get(),
                current.toughness.unwrap().get(),
            )
        };
        assert_eq!(stats(&engine), boosted);
        for _ in 0..40 {
            let view = engine.project(vizier_core::PlayerId(1));
            if view.turn.active_player == Some(vizier_core::PlayerId(2)) {
                break;
            }
            let player = view.priority.holder.expect("normal combat priority");
            let revision = engine.state().revision();
            let outcome = engine.submit(
                vizier_magic::MagicCommandMeta {
                    match_id: engine.match_id(),
                    command_id: vizier_core::ClientCommandId(20_000 + revision.0),
                    actor: vizier_core::ActorId(u64::from(player.0)),
                    player,
                    base_revision: revision,
                    origin: vizier_magic::CommandOrigin::Player,
                },
                vizier_magic::MagicCommand::PassPriority,
            );
            assert!(
                matches!(outcome, vizier_magic::MagicOutcome::Committed(_)),
                "{outcome:?}"
            );
        }
        assert_eq!(
            engine.project(vizier_core::PlayerId(1)).turn.active_player,
            Some(vizier_core::PlayerId(2))
        );
        assert_eq!(stats(&engine), printed);
    }
}

#[test]
fn hypothetical_afflict_zero_creates_a_pending_trigger_on_both_boundaries() {
    use crate::{ExecutionPath, execute_fixture_with_path};
    use vizier_core::PlayerId;

    let source = include_str!("testdata/afflict-hypothetical-zero.mtg");
    let parsed = parse_input(source, "afflict-zero-pending.mtg").unwrap();
    let compiler =
        CasePackCompiler::for_named_cards(&["Plains", "Island", "Swamp", "Mountain", "Forest"])
            .unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    assert_eq!(input.actions.len(), 4);
    let mut held_input = input.clone();
    held_input.actions.truncate(3);
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let held = execute_fixture_with_path(
            build_fixture(&input, pack.clone()).unwrap(),
            &held_input,
            path,
        )
        .unwrap();
        assert_eq!(
            held.report.category,
            CaseCategory::Legal,
            "{path:?}: {:?}",
            held.report
        );
        for viewer in [PlayerId(1), PlayerId(2)] {
            let graph = held
                .fixture
                .engine
                .semantic_reference_graph(viewer)
                .unwrap();
            assert_eq!(graph.stack.len(), 1, "{path:?} {viewer:?}");
            assert!(graph.stack[0].spell.is_none(), "{path:?} {viewer:?}");
        }
        let done =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &input, path)
                .unwrap();
        assert_eq!(
            done.report.category,
            CaseCategory::Legal,
            "{path:?}: {:?}",
            done.report
        );
        assert!(
            done.fixture
                .engine
                .semantic_reference_graph(PlayerId(1))
                .unwrap()
                .stack
                .is_empty()
        );
        let output = crate::serialize_observation(&crate::observe(&done, &input).unwrap()).unwrap();
        for fact in ["A.life = 20;", "B.life = 20;"] {
            assert!(
                output.lines().any(|line| line == fact),
                "{path:?}: {output}"
            );
        }
    }
}
