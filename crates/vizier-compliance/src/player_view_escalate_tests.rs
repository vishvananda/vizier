//! Escalate uses the issued mode and payment path through both permitted views.
use vizier_core::{ActorId, ClientCommandId, PlayerId};
use vizier_magic::state::ModeId;
use vizier_magic::{
    CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, ManaPaymentChoice,
};

fn submit(engine: &mut MagicEngine, player: PlayerId, command: MagicCommand) {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: engine
            .pending_command_id()
            .unwrap_or_else(|| ClientCommandId(engine.state().revision().0 + 500)),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state().revision(),
        origin: CommandOrigin::Player,
    };
    let outcome = engine.submit(meta, command);
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_)
                | MagicOutcome::SuspendedModes(_)
                | MagicOutcome::Suspended(_)
                | MagicOutcome::SuspendedPayment(_)
        ),
        "{outcome:?}"
    );
}

fn advance(engine: &mut MagicEngine) {
    if let Some(pending) = engine.pending_mode_decision() {
        submit(
            engine,
            pending.player,
            MagicCommand::ChooseModes {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                modes: vec![ModeId(3), ModeId(1), ModeId(2)],
            },
        );
    } else if let Some(pending) = engine.pending_payment() {
        submit(
            engine,
            pending.player,
            MagicCommand::ChoosePayment {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
        );
    } else {
        crate::player_view_sequence_tests::pass(engine);
    }
}

pub(crate) fn selected_costs_and_modes_survive_independent_recipient_roots() {
    let source = include_str!("testdata/escalate-three-modes-original.mtg");
    let mut fixture = crate::player_view_sequence_tests::ready(source);
    let payer = fixture.players["A"];
    for boundary in 0..6 {
        for viewer in fixture.engine.players() {
            let graph = fixture.engine.semantic_reference_graph(viewer).unwrap();
            let rebuilt = crate::player_view_sequence_tests::rebuild(&fixture.engine, &graph);
            if [1, 2].contains(&boundary) && viewer != payer {
                assert!(matches!(
                    &rebuilt,
                    Err(vizier_magic::SimulationError::IncompleteKnowledge)
                ));
                continue;
            }
            let mut root = rebuilt.unwrap_or_else(|error| {
                panic!("Escalate boundary {boundary}, viewer {viewer:?}: {error:?}")
            });
            for recipient in fixture.engine.players() {
                assert_eq!(
                    root.semantic_reference_graph(recipient).unwrap(),
                    fixture.engine.semantic_reference_graph(recipient).unwrap()
                );
            }
            if boundary > 0 && boundary < 5 {
                let mut native = crate::player_view_sequence_tests::checkpoint(&fixture.engine);
                advance(&mut native);
                advance(&mut root);
                for recipient in fixture.engine.players() {
                    assert_eq!(
                        native.semantic_reference_graph(recipient).unwrap(),
                        root.semantic_reference_graph(recipient).unwrap()
                    );
                }
            }
        }
        if boundary == 0 {
            submit(
                &mut fixture.engine,
                payer,
                MagicCommand::CastSpell {
                    object: fixture.objects["subject"],
                },
            );
        } else if boundary < 5 {
            advance(&mut fixture.engine);
        }
    }
    assert_eq!(
        fixture
            .engine
            .semantic_reference_graph(payer)
            .unwrap()
            .players
            .iter()
            .find(|player| player.id == payer)
            .unwrap()
            .life
            .get(),
        29
    );
}

pub(crate) fn mana_and_modes_agree_through_player_view() {
    compare_cases(&[
        ("foundation/02-casting/escalate-first-mode", 0),
        ("foundation/02-casting/escalate-second-mode", 0),
        ("foundation/02-casting/escalate-subset", 0),
        (
            "../../crates/vizier-compliance/src/testdata/escalate-three-modes-original",
            0,
        ),
        ("foundation/02-casting/escalate-insufficient", 1),
        ("foundation/02-casting/escalate-unpaid", 1),
    ]);
}

pub(crate) fn color_and_refusals_agree_through_player_view() {
    compare_cases(&[
        ("foundation/02-casting/escalate-wrong-color", 1),
        ("foundation/02-casting/escalate-duplicate-mode", 1),
        ("foundation/02-casting/escalate-no-modes", 1),
        ("foundation/02-casting/escalate-without-keyword", 0),
        ("foundation/02-casting/escalate-reduction-once", 1),
        ("foundation/02-casting/escalate-colored-paid", 0),
        ("foundation/02-casting/escalate-reduction", 0),
    ]);
}

pub(crate) fn discard_costs_agree_through_player_view() {
    compare_cases(&[
        ("sets/EMN/collective-brutality-escalates-twice", 0),
        ("foundation/02-casting/escalate-discard-reused", 1),
        ("foundation/02-casting/escalate-discard-unpaid", 1),
        ("foundation/02-casting/escalate-discard-single", 0),
    ]);
}

#[test]
fn tap_costs_agree_through_player_view() {
    compare_cases(&[
        ("foundation/02-casting/escalate-tap-twice", 0),
        ("foundation/02-casting/escalate-tap-reused", 1),
        ("foundation/02-casting/escalate-tap-unpaid", 1),
        ("foundation/02-casting/escalate-tap-single", 0),
        ("foundation/02-casting/escalate-tap-target-self-control", 0),
        ("foundation/02-casting/escalate-tap-foreign", 1),
        ("foundation/02-casting/escalate-tap-already-tapped", 1),
    ]);
}

pub(crate) fn expiry_and_exemplars_agree_through_player_view() {
    compare_cases(&[
        ("foundation/02-casting/escalate-expiry", 0),
        ("sets/EMN/borrowed-malevolence", 0),
        ("sets/EMN/borrowed-hostility", 0),
        ("sets/EMN/borrowed-grace", 0),
    ]);
}

fn compare_cases(cases: &[(&str, u8)]) {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let cases = cases
        .iter()
        .map(|(case, expected)| {
            let relative = format!("compliance/cases/{case}.mtg");
            let source = std::fs::read(root.join(&relative)).unwrap();
            (relative, source, *expected)
        })
        .collect::<Vec<_>>();
    let sources = cases
        .iter()
        .map(|(_, source, _)| source.as_slice())
        .collect::<Vec<_>>();
    let oracle = include_str!("../../../fixtures/cards/escalate-exemplars.jsonl")
        .lines()
        .chain(
            include_str!("testdata/brutality-original/collective-brutality-source.jsonl").lines(),
        )
        .map(|line| serde_json::from_str::<vizier_content_magic::CardSource>(line).unwrap())
        .collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &oracle).unwrap();
    let mut failures = Vec::new();
    for (relative, source, expected) in cases {
        let native = run(&source, &relative, crate::ExecutionPath::Native);
        let recipient = run(&source, &relative, crate::ExecutionPath::PlayerView);
        if native.code != expected
            || recipient.code != expected
            || (expected == 0 && native.output != recipient.output)
        {
            failures.push(format!(
                "{relative}: expected {expected}; Native {}: {}; PlayerView {}: {}",
                native.code,
                String::from_utf8_lossy(&native.output),
                recipient.code,
                String::from_utf8_lossy(&recipient.output)
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

pub(crate) fn paid_nonmana_costs_rebuild_for_both_recipients() {
    for source in [
        include_str!("testdata/brutality-original/escalate-discard-twice.mtg"),
        include_str!("../../../compliance/cases/foundation/02-casting/escalate-tap-twice.mtg"),
    ] {
        let held = crate::player_view_retained_cost_tests::roots::held_case(source);
        for viewer in held.players() {
            let graph = held.semantic_reference_graph(viewer).unwrap();
            let wire = vizier_magic_wire::encode_reference_graph(&graph).unwrap();
            let decoded =
                vizier_magic_wire::decode_reference_graph(&wire, held.card_pack()).unwrap();
            assert_eq!(decoded, graph);
            let hypothesis = crate::player_view_retained_cost_tests::roots::truth(&held, &graph);
            let mut rebuilt = MagicEngine::from_semantic_graph(
                held.match_id(),
                [0xe5; 32],
                held.card_pack().clone(),
                &decoded,
                &hypothesis,
            )
            .unwrap();
            for recipient in held.players() {
                assert_eq!(
                    rebuilt.semantic_reference_graph(recipient).unwrap(),
                    held.semantic_reference_graph(recipient).unwrap()
                );
            }
            let mut native = crate::player_view_sequence_tests::checkpoint(&held);
            for _ in 0..2 {
                crate::player_view_sequence_tests::pass(&mut native);
                crate::player_view_sequence_tests::pass(&mut rebuilt);
            }
            for recipient in held.players() {
                assert_eq!(
                    rebuilt.semantic_reference_graph(recipient).unwrap(),
                    native.semantic_reference_graph(recipient).unwrap()
                );
            }
        }
    }
}

/// Synthetic combination has no printed Oracle exemplar; preserve its exact cost-order proof here.
#[test]
fn affinity_reduces_aggregated_escalate_once() {
    const LEGAL: &str = r#"compliance = 3;
id = "foundation.escalate.reduction";
case = "Escalate reduction";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["escalate", "modal", "additional-cost"];
covers = ["601.2b", "601.2c", "601.2f", "601.2h", "608.2c", "702.120a"];

definitions {
  card @subject { name = "Generic Escalate Subject"; mana_cost = [colored blue 1]; types = [instant]; oracle_text = "Affinity for artifacts\nEscalate {2}\nChoose one or more —\n• You gain 2 life.\n• You gain 3 life.\n• You gain 4 life."; }
  card @blank { name = "Generic Cost Card"; types = [artifact]; }
  card @payer { name = "Generic Cost Creature"; types = [creature]; power = 2; toughness = 3; }

}
state {
  card @subject as $subject { owner = A; zone = hand; }
  mana A = { blue: 1, colorless: 3 };
  card @blank as $reducer { owner = A; controller = A; zone = battlefield; }
}
actions {
  A cast $subject choosing { mode_group 1 = [mode 1, mode 2, mode 3];  };
}
"#;
    const UNDERPAID: &str = r#"compliance = 3;
id = "foundation.escalate.reduction_once";
case = "Escalate reduction once";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["escalate", "modal", "additional-cost"];
covers = ["601.2b", "601.2c", "601.2f", "601.2h", "608.2c", "702.120a"];

definitions {
  card @subject { name = "Generic Escalate Subject"; mana_cost = [colored blue 1]; types = [instant]; oracle_text = "Affinity for artifacts\nEscalate {2}\nChoose one or more —\n• You gain 2 life.\n• You gain 3 life.\n• You gain 4 life."; }
  card @blank { name = "Generic Cost Card"; types = [artifact]; }
  card @payer { name = "Generic Cost Creature"; types = [creature]; power = 2; toughness = 3; }

}
state {
  card @subject as $subject { owner = A; zone = hand; }
  mana A = { blue: 1, colorless: 2 };
  card @blank as $reducer { owner = A; controller = A; zone = battlefield; }
}
actions {
  A cast $subject choosing { mode_group 1 = [mode 1, mode 2, mode 3];  };
}
"#;
    let sources = [LEGAL.as_bytes(), UNDERPAID.as_bytes()];
    let mut run = crate::adapter::fixture_session_for_sources(&sources)
        .expect("compile the synthetic compound cost cases");
    for (name, source, expected) in [
        ("escalate-paid", LEGAL, 0),
        ("escalate-underpaid", UNDERPAID, 1),
    ] {
        let native = run(source.as_bytes(), name, crate::ExecutionPath::Native);
        let recipient = run(source.as_bytes(), name, crate::ExecutionPath::PlayerView);
        assert_eq!(native.code, expected, "{name} native: {:?}", native.output);
        assert_eq!(
            recipient.code, expected,
            "{name} recipient: {:?}",
            recipient.output
        );
        if expected == 0 {
            assert_eq!(native.output, recipient.output, "{name} observations");
            let observation = String::from_utf8_lossy(&native.output);
            assert!(
                observation.contains("A.life = 29;"),
                "{name}: {observation}"
            );
        }
    }
}

#[test]
fn hypothetical_three_modes_require_both_generic_escalate_payments() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "escalate-three-mode-insufficient",
        include_bytes!("testdata/escalate-three-mode-insufficient.mtg"),
        include_str!("testdata/escalate-three-mode-insufficient.check"),
    )]);
}

/// Exercises the printed three-mode spell across freshly rebuilt recipient roots.
#[test]
fn printed_collective_resistance_modes_targets_payment_and_resolution_rebuild() {
    use vizier_magic::state::ZoneKind;
    use vizier_magic::{Target, TargetSelection};

    fn next(engine: &mut MagicEngine, payer: PlayerId) {
        if let Some(pending) = engine.pending_mode_decision() {
            submit(
                engine,
                pending.player,
                MagicCommand::ChooseModes {
                    decision_id: pending.id,
                    decision_revision: pending.expected_revision,
                    modes: vec![ModeId(3), ModeId(1), ModeId(2)],
                },
            );
        } else if let Some(pending) = engine.pending_target_decision() {
            // These three fixtures each expose exactly one legal object. The
            // objects are rebound in each root rather than using host IDs.
            let expected: std::collections::BTreeSet<_> =
                ["Urza's Bauble", "Seal of Fire", "Grizzly Bears"]
                    .into_iter()
                    .map(|name| engine.card_pack().id_for_name(name).unwrap())
                    .collect();
            let mut seen = std::collections::BTreeSet::new();
            let groups: Vec<_> = pending
                .groups
                .iter()
                .map(|group| {
                    let [Target::Object(object)] = group.legal_targets.as_slice() else {
                        panic!("group {}: {:?}", group.id, group.legal_targets);
                    };
                    let definition = engine
                        .state()
                        .objects()
                        .get(*object)
                        .and_then(|row| row.representation.card_like())
                        .and_then(vizier_magic::state::CardLikeRepresentation::card_definition)
                        .expect("printed mode target");
                    assert!(seen.insert(definition));
                    TargetSelection {
                        group_id: group.id,
                        targets: vec![Target::Object(*object)],
                        divisions: Vec::new(),
                    }
                })
                .collect();
            assert_eq!(seen, expected);
            submit(
                engine,
                pending.player,
                MagicCommand::ChooseTargets {
                    decision_id: pending.id,
                    decision_revision: pending.expected_revision,
                    groups,
                },
            );
        } else if let Some(pending) = engine.pending_payment() {
            assert_eq!(pending.player, payer);
            submit(
                engine,
                pending.player,
                MagicCommand::ChoosePayment {
                    decision_id: pending.id,
                    decision_revision: pending.expected_revision,
                    choice: ManaPaymentChoice::auto_pay(),
                },
            );
        } else {
            crate::player_view_sequence_tests::pass(engine);
        }
    }

    let source = include_str!("testdata/collective-resistance-three-modes.mtg");
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Collective Resistance",
        "Urza's Bauble",
        "Seal of Fire",
        "Grizzly Bears",
    ])
    .expect("printed Resistance compiler");
    let parsed = crate::parse_input(source, "printed Resistance root").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let mut fixture = crate::build_fixture(&input, pack).unwrap();
    let payer = fixture.players["A"];
    let opponent = fixture.players["B"];
    let targets = [
        fixture.objects["artifact"],
        fixture.objects["enchantment"],
        fixture.objects["recipient"],
    ];

    submit(
        &mut fixture.engine,
        payer,
        MagicCommand::CastSpell {
            object: fixture.objects["subject"],
        },
    );
    // Inspect each choice boundary and both priority passes; compare continuations
    // from each viewer's independently decoded graph with the authoritative state.
    for boundary in 0..6 {
        for viewer in fixture.engine.players() {
            let graph = fixture.engine.semantic_reference_graph(viewer).unwrap();
            let rebuilt = crate::player_view_sequence_tests::rebuild(&fixture.engine, &graph);
            if viewer != payer
                && (fixture.engine.pending_mode_decision().is_some()
                    || fixture.engine.pending_target_decision().is_some()
                    || fixture.engine.pending_payment().is_some())
                && matches!(
                    &rebuilt,
                    Err(vizier_magic::SimulationError::IncompleteKnowledge)
                )
            {
                continue;
            }
            let mut root = rebuilt.unwrap_or_else(|error| {
                panic!("Resistance boundary {boundary}, viewer {viewer:?}: {error:?}")
            });
            for recipient in fixture.engine.players() {
                assert_eq!(
                    root.semantic_reference_graph(recipient).unwrap(),
                    fixture.engine.semantic_reference_graph(recipient).unwrap()
                );
            }
            if boundary < 5 {
                let mut native = crate::player_view_sequence_tests::checkpoint(&fixture.engine);
                next(&mut native, payer);
                next(&mut root, payer);
                for recipient in fixture.engine.players() {
                    assert_eq!(
                        native.semantic_reference_graph(recipient).unwrap(),
                        root.semantic_reference_graph(recipient).unwrap()
                    );
                }
            }
        }
        if boundary < 5 {
            next(&mut fixture.engine, payer);
        }
    }
    let flow = fixture.engine.state().active_flow_context().unwrap();
    let battlefield = flow
        .objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
        .unwrap();
    assert!(battlefield.contains(&targets[2]));
    assert!(!battlefield.contains(&targets[0]));
    assert!(!battlefield.contains(&targets[1]));
    let graveyard = flow
        .objects_in(flow.location(ZoneKind::Graveyard, Some(opponent)).unwrap())
        .unwrap();
    assert_eq!(graveyard.len(), 2, "both printed destroy modes resolve");
    let current = fixture.engine.current_characteristics(targets[2]).unwrap();
    for name in ["Hexproof", "Indestructible"] {
        let keyword = fixture
            .engine
            .card_pack()
            .catalog()
            .registries
            .keywords
            .id_for(name)
            .unwrap();
        assert!(
            current.keywords.contains(&keyword),
            "printed creature mode grants {name}"
        );
    }
}

#[path = "player_view_brutality_recipient_tests.rs"]
mod brutality_recipient_tests;
/// Preserve the original blue instant's exact cost-reuse and underpayment probes.
#[test]
fn synthetic_discard_escalate_originals_remain_paired() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "private.escalate.discard_twice",
            include_bytes!("testdata/brutality-original/escalate-discard-twice.mtg").as_slice(),
            include_str!("testdata/brutality-original/escalate-discard-twice.check"),
        ),
        (
            "private.escalate.discard_reused",
            include_bytes!("testdata/brutality-original/escalate-discard-reused.mtg").as_slice(),
            include_str!("testdata/brutality-original/escalate-discard-reused.check"),
        ),
        (
            "private.escalate.discard_unpaid",
            include_bytes!("testdata/brutality-original/escalate-discard-unpaid.mtg").as_slice(),
            include_str!("testdata/brutality-original/escalate-discard-unpaid.check"),
        ),
    ]);
}
