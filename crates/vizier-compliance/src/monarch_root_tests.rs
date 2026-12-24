//! Recipient round trips and independent roots across the monarchy resolution.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input,
};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic::{
    CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    SemanticRootHypothesis,
};
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

fn pass_round(engine: &mut MagicEngine, next: &mut u64) {
    for _ in 0..2 {
        let player = engine.project(PlayerId(1)).priority.holder.unwrap();
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(*next),
            actor: ActorId(u64::from(player.0)),
            player,
            base_revision: engine.state().revision(),
            origin: CommandOrigin::Player,
        };
        let outcome = engine.submit(meta, MagicCommand::PassPriority);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        *next += 1;
    }
}

pub(crate) fn monarch_spell_entry_trigger_and_inherent_draw_roundtrip_to_independent_roots() {
    combat_transfer_root_preserves_the_new_monarch_recipient();
    let source = include_str!("../../../compliance/cases/foundation/monarch/entry-draw.mtg")
        .replace(
            "  card oracle \"17dbbca3-ac1c-4d4e-9618-3e66ac3ccd24\" as $draw { owner = A; zone = library; }\n",
            "",
        );
    let parsed = parse_input(&source, "monarch roots").unwrap();
    let compiler =
        CasePackCompiler::for_named_cards(&["Plains", "Island", "Swamp", "Mountain", "Forest"])
            .unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let mut input = elaborate_input(parsed, &pack).unwrap();
    input.actions.truncate(1);
    let Some(vizier_protocol::vizier::test::compliance::v1::action::Kind::Cast(action)) =
        input.actions[0].kind.as_mut()
    else {
        panic!("cast");
    };
    action.hold = true;
    let fixture = build_fixture(&input, pack).unwrap();
    let result = execute_fixture(fixture, &input).unwrap();
    assert_eq!(result.report.category, CaseCategory::Legal);
    let mut engine = result.fixture.engine;
    let mut next = 1000;
    for stage in 0..4 {
        assert_eq!(
            engine
                .project(PlayerId(1))
                .players
                .iter()
                .find(|p| p.id == PlayerId(1))
                .unwrap()
                .monarch,
            stage >= 2
        );
        let restored = MagicEngine::from_serialization_record(
            engine.card_pack().clone(),
            engine.serialization_record(),
        )
        .unwrap();
        assert_eq!(
            restored.serialization_record(),
            engine.serialization_record()
        );
        for viewer in [PlayerId(1), PlayerId(2)] {
            let graph = engine.semantic_reference_graph(viewer).unwrap();
            let decoded = decode_reference_graph(
                &encode_reference_graph(&graph).unwrap(),
                engine.card_pack(),
            )
            .unwrap();
            assert_eq!(decoded, graph);
            let mut hypothesis = SemanticRootHypothesis {
                rights: engine.recipient_hidden_rights(viewer).unwrap(),
                ..Default::default()
            };
            for player in engine.players() {
                hypothesis.hands.insert(player, Vec::new());
                hypothesis.libraries.insert(player, Vec::new());
            }
            let mut rebuilt = MagicEngine::from_semantic_graph(
                MatchId([72; 16]),
                [72; 32],
                engine.card_pack().clone(),
                &decoded,
                &hypothesis,
            )
            .unwrap();
            if stage < 3 {
                let mut native = engine.clone();
                let mut native_next = 2000;
                let mut root_next = 2000;
                pass_round(&mut native, &mut native_next);
                pass_round(&mut rebuilt, &mut root_next);
                assert_eq!(
                    native
                        .project(viewer)
                        .players
                        .iter()
                        .map(|p| (p.id, p.monarch))
                        .collect::<Vec<_>>(),
                    rebuilt
                        .project(viewer)
                        .players
                        .iter()
                        .map(|p| (p.id, p.monarch))
                        .collect::<Vec<_>>()
                );
            }
        }
        if stage < 3 {
            pass_round(&mut engine, &mut next);
        }
    }
}

fn combat_transfer_root_preserves_the_new_monarch_recipient() {
    for (case, action_count, expected) in [
        ("combat-transfer", 11, PlayerId(2)),
        ("combat-controller-changes", 15, PlayerId(1)),
        // The count includes the payment actions of both spells.
        ("combat-controller-changes-then-leaves", 29, PlayerId(1)),
    ] {
        transfer_root(case, action_count, expected);
    }
}

fn transfer_root(case: &str, action_count: usize, expected: PlayerId) {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let source = std::fs::read_to_string(
        root.join(format!("compliance/cases/foundation/monarch/{case}.mtg")),
    )
    .unwrap()
    .replace(
        "  B attack [$attacker] at A;",
        "  B attack [$attacker] at A hold;\n  A block [];",
    );
    let parsed = parse_input(&source, "monarch transfer roots").unwrap();
    let compiler =
        CasePackCompiler::for_named_cards(&["Plains", "Island", "Swamp", "Mountain", "Forest"])
            .unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let filler = pack.id_for_name("Urza's Bauble").unwrap();
    let mut input = elaborate_input(parsed, &pack).unwrap();
    input.actions.truncate(action_count);
    let fixture = build_fixture(&input, pack).unwrap();
    let result = execute_fixture(fixture, &input).unwrap();
    assert_eq!(
        result.report.category,
        CaseCategory::Legal,
        "{:?}",
        result.report
    );
    let engine = result.fixture.engine;
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        assert!(
            graph
                .stack
                .iter()
                .any(|entry| entry
                    .references
                    .inherent
                    .as_ref()
                    .is_some_and(|announcement| announcement.controller == PlayerId(1)
                        && announcement.kind
                            == vizier_magic::state::InherentAbilityKind::MonarchTransfer
                        && announcement.subject.is_some()))
        );
        let announcement = graph
            .stack
            .iter()
            .find_map(|entry| entry.references.inherent.as_ref())
            .unwrap();
        assert_eq!(
            matches!(
                announcement.subject,
                Some(vizier_magic::SemanticObjectReference::Snapshot(_))
            ),
            case.ends_with("then-leaves")
        );
        let decoded =
            decode_reference_graph(&encode_reference_graph(&graph).unwrap(), engine.card_pack())
                .unwrap();
        assert_eq!(decoded, graph);
        let mut hypothesis = SemanticRootHypothesis {
            rights: engine.recipient_hidden_rights(viewer).unwrap(),
            ..Default::default()
        };
        hypothesis.hands.insert(PlayerId(1), vec![filler]);
        hypothesis.hands.insert(PlayerId(2), vec![filler]);
        hypothesis.libraries.insert(PlayerId(1), Vec::new());
        hypothesis.libraries.insert(PlayerId(2), vec![filler]);
        for snapshot in &graph.snapshots {
            if matches!(
                snapshot.incarnation,
                vizier_magic::SemanticIncarnation::Departed(_)
            ) {
                let rows = graph
                    .zones
                    .iter()
                    .flat_map(|zone| &zone.cards)
                    .filter(|row| {
                        row.owner == snapshot.owner
                            && row.representation.card_definition()
                                == snapshot.representation.card_definition()
                    })
                    .collect::<Vec<_>>();
                let [successor] = rows.as_slice() else {
                    panic!("{case}: unique public snapshot successor");
                };
                hypothesis
                    .successors
                    .insert(snapshot.handle, successor.handle);
            }
        }

        let mut rebuilt = MagicEngine::from_semantic_graph(
            MatchId([74; 16]),
            [74; 32],
            engine.card_pack().clone(),
            &decoded,
            &hypothesis,
        )
        .unwrap_or_else(|error| {
            panic!(
                "{case} viewer {viewer:?}: {error:?}; diagnostic={:?}",
                vizier_magic::fault_capture::notes().subject
            )
        });
        let mut native = engine.clone();
        let mut native_next = 2000;
        let mut root_next = 2000;
        pass_round(&mut native, &mut native_next);
        pass_round(&mut rebuilt, &mut root_next);
        for result in [&native, &rebuilt] {
            let view = result.project(viewer);
            for player in &view.players {
                assert_eq!(player.monarch, player.id == expected, "{case}");
            }
        }
        let mut forged = decoded;
        forged
            .stack
            .iter_mut()
            .find_map(|entry| entry.references.inherent.as_mut())
            .unwrap()
            .subject = Some(vizier_magic::SemanticObjectReference::Present(
            vizier_magic::AnalysisHandle(99),
        ));
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([75; 16]),
                [75; 32],
                engine.card_pack().clone(),
                &forged,
                &hypothesis
            )
            .is_err()
        );
    }
}
