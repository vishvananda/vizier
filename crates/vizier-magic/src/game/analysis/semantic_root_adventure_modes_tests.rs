//! Recipient review: Adventure reuses the existing face-choice representation.
//! The shared layout owner supplies the exact hand-cast mode contract. The case
//! foundation.discovery.83cdf6dd3446 exercises both serialized recipients and
//! independent roots through targeting, payment, resolution and exile; the
//! regressions here cover both faces and reject forged mode bounds and domains.
use super::*;
use crate::state::ZoneKind;
use crate::{
    SemanticHiddenCardSlot, SemanticIncarnation, SemanticOpaqueFaceDown, SemanticReferenceGraph,
    SemanticRootHypothesis, SemanticRowRepresentation, SemanticSnapshotHandle,
};
use std::collections::BTreeMap;
use vizier_content_magic::CardDefId;
use vizier_core::{EventSeq, PlayerId};

#[cfg(test)]
#[path = "../../../examples/support/discovery_audit_truth.rs"]
mod discovery_audit_truth;

const ADVENTURES: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/adventure-foundation.jsonl"
));
const FOREST: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000718","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","produced_mana":["G"]}"#;
const ALLY: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000719","name":"Generic Adventure Ally","layout":"normal","mana_cost":"","type_line":"Creature","power":"2","toughness":"2"}"#;

pub(super) fn assert_pending_adventure_round_trip() {
    discovery_native_hidden_world_reconciles_retained_successors();
    let (engine, pack) = suspended_adventure();
    assert!(engine.validate_in_flight().is_ok());
    assert_invalid_mode_contracts(&engine);
    assert_recipient_boundary(&engine);
    let graph = engine
        .semantic_reference_graph(PlayerId(1))
        .expect("pending Adventure graph");
    let hypothesis = truth(&engine, &graph);
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([84; 16]),
        [84; 32],
        pack.clone(),
        &graph,
        &hypothesis,
    )
    .expect("pending Adventure root");
    assert_eq!(
        root.semantic_reference_graph(PlayerId(1))
            .expect("rebuilt graph"),
        graph
    );
    let original = HypotheticalPosition::new(engine, 83, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 84, bindings);
    let answers = original.pending_answers(16).expect("original choices");
    assert_eq!(
        rebuilt.pending_answers(16).expect("rebuilt choices"),
        answers
    );
    for answer in answers.choices {
        let SimulationTransition::Complete {
            position: actual, ..
        } = original
            .fork_after_answer(&answer, 100_000)
            .expect("native face answer")
        else {
            panic!("native face answer did not complete")
        };
        let SimulationTransition::Complete {
            position: restored, ..
        } = rebuilt
            .fork_after_answer(&answer, 100_000)
            .expect("root face answer")
        else {
            panic!("root face answer did not complete")
        };
        assert_eq!(
            restored
                .engine
                .semantic_reference_graph(PlayerId(1))
                .unwrap(),
            actual.engine.semantic_reference_graph(PlayerId(1)).unwrap()
        );
        assert_recipient_boundary(&actual.engine);
        if actual.engine.pending_target_decision().is_some() {
            assert_target_answers(&actual);
        } else if actual.engine.pending_payment().is_some() {
            assert_payment_root(&actual);
        }
    }
}

fn discovery_native_hidden_world_reconciles_retained_successors() {
    discovery_audit_truth::assert_native_hidden_world_rebinds_stale_sampled_successor();
    let (engine, pack) = suspended_adventure();
    let mut graph = engine.semantic_reference_graph(PlayerId(1)).unwrap();
    let ally = pack.id_for_name("Generic Adventure Ally").unwrap();
    let forest = pack.id_for_name("Forest").unwrap();
    let owner = PlayerId(2);
    let row = graph
        .battlefield
        .iter()
        .find(|row| row.representation.card_definition() == Some(ally))
        .unwrap();
    let snapshot = |handle, incarnation| crate::SemanticSnapshotIdentity {
        handle: SemanticSnapshotHandle(handle),
        incarnation: SemanticIncarnation::Departed(crate::SemanticPastIncarnationHandle(
            incarnation,
        )),
        owner,
        location: row.location,
        characteristics: row.characteristics.clone(),
        counters: row.counters.clone(),
        keyword_counter_stamps: row.keyword_counter_stamps.clone(),
        designations: row.designations.clone(),
        permanent: row.permanent.clone(),
        relations: row.relations.clone(),
        representation: row.representation.clone(),
        references: row.references.clone(),
        foretold_at: row.foretold_at,
    };
    let opaque = SemanticRowRepresentation::OpaqueFaceDown(SemanticOpaqueFaceDown {
        rule: crate::game::manifest::MANIFEST_FACE_DOWN,
        cast_method: None,
        mask_payment: None,
    });
    let mut second_capture = snapshot(8, 1);
    second_capture.representation = opaque.clone();
    let mut third_card = snapshot(10, 3);
    third_card.representation = opaque;
    graph.snapshots = vec![snapshot(7, 1), second_capture, snapshot(9, 2), third_card];
    // Individually visible cards must keep their visible links. They cannot
    // satisfy any hidden historical successor, even with the same definition.
    graph
        .visible_other_hands
        .push(crate::SemanticVisibleHandCard {
            handle: crate::AnalysisHandle(91),
            definition: ally,
            owner,
            perpetual: Vec::new(),
        });
    graph.visible_library.push(crate::SemanticRevealedDrawCard {
        handle: crate::AnalysisHandle(92),
        definition: ally,
        owner,
        depth: 0,
        perpetual: Vec::new(),
    });
    let stale_slot = SemanticHiddenCardSlot {
        owner,
        zone: ZoneKind::Library,
        index: 99,
    };
    let mut hypothesis = SemanticRootHypothesis::default();
    hypothesis.hands.insert(
        graph.viewer,
        graph
            .recipient_hand
            .iter()
            .map(|card| card.definition)
            .collect(),
    );
    hypothesis.hands.insert(owner, vec![ally, forest]);
    hypothesis
        .libraries
        .insert(owner, vec![ally, forest, ally, ally]);
    for snapshot in &graph.snapshots {
        hypothesis
            .hidden_successors
            .insert(snapshot.handle, stale_slot);
    }
    let unreconciled = hypothesis.clone();
    discovery_audit_truth::reconcile(&pack, &graph, &mut hypothesis).unwrap();
    let links = &hypothesis.hidden_successors;
    assert_eq!(
        links[&SemanticSnapshotHandle(7)],
        links[&SemanticSnapshotHandle(8)]
    );
    assert_ne!(
        links[&SemanticSnapshotHandle(7)],
        links[&SemanticSnapshotHandle(9)]
    );
    let unique = [7, 9, 10].map(|handle| links[&SemanticSnapshotHandle(handle)]);
    assert_eq!(
        unique
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        3
    );
    for slot in unique {
        assert_eq!(slot.owner, owner);
        assert_ne!(slot.index, 0, "visible slots are already bound");
    }
    assert_eq!(hypothesis.hands, unreconciled.hands);
    assert_eq!(hypothesis.libraries, unreconciled.libraries);
    assert_eq!(hypothesis.successors, unreconciled.successors);

    // Matching must use the whole class of distinct incarnations and commit
    // atomically; a visible duplicate is no substitute for a missing hidden copy.
    let mut insufficient = unreconciled.clone();
    insufficient.libraries.get_mut(&owner).unwrap()[3] = forest;
    let before = insufficient.hidden_successors.clone();
    assert_eq!(
        discovery_audit_truth::reconcile(&pack, &graph, &mut insufficient),
        Err("native hidden successors have no distinct matching slots")
    );
    assert_eq!(insufficient.hidden_successors, before);
    let mut partial = unreconciled.clone();
    partial.hidden_successors.remove(&SemanticSnapshotHandle(8));
    assert_eq!(
        discovery_audit_truth::reconcile(&pack, &graph, &mut partial),
        Err("inconsistent sampled hidden successor group")
    );
    let mut wrong_owner = unreconciled;
    let cards = wrong_owner.libraries.remove(&owner).unwrap();
    wrong_owner.libraries.insert(graph.viewer, cards);
    assert_eq!(
        discovery_audit_truth::reconcile(&pack, &graph, &mut wrong_owner),
        Err("native hidden zones have no matching successor slot")
    );
}

fn assert_invalid_mode_contracts(engine: &MagicEngine) {
    use crate::game::in_flight::InFlightStage;
    use crate::state::ModeId;
    for stage in [
        InFlightStage::Modes {
            gift: crate::state::GiftPromise::Unannounced,
            minimum: 0,
            maximum: 1,
            modes: vec![ModeId(1), ModeId(2)],
        },
        InFlightStage::Modes {
            gift: crate::state::GiftPromise::Unannounced,
            minimum: 1,
            maximum: 2,
            modes: vec![ModeId(1), ModeId(2)],
        },
        InFlightStage::Modes {
            gift: crate::state::GiftPromise::Unannounced,
            minimum: 1,
            maximum: 1,
            modes: vec![ModeId(2), ModeId(1)],
        },
        InFlightStage::Modes {
            gift: crate::state::GiftPromise::Unannounced,
            minimum: 1,
            maximum: 1,
            modes: vec![ModeId(1), ModeId(3)],
        },
    ] {
        let mut forged = engine.clone();
        let cursor = forged.in_flight.as_mut().unwrap();
        cursor.stage = stage;
        cursor.refresh_hash();
        assert_eq!(
            forged.validate_in_flight(),
            Err(crate::EngineFault::InvalidInFlightModes)
        );
    }
}

fn assert_recipient_boundary(engine: &MagicEngine) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let player = projected_view(engine, viewer);
        if viewer == PlayerId(2) && engine.pending_mode_decision().is_some() {
            assert!(player.view().mode.is_none());
            assert!(player.recipient().graph().pending_modes.is_none());
            assert!(player.decision_parent().is_none());
        }
        let imported = crate::PlayerView::from_parts(
            engine.card_pack(),
            player.match_id(),
            player.projection_epoch(),
            player.view().clone(),
            player.recipient().clone(),
            (
                player.text_recipes().clone(),
                player.trigger_text_recipes().clone(),
            ),
            player.decision_parent(),
        )
        .expect("recipient parts round trip");
        assert_eq!(imported.recipient(), player.recipient());
        assert_eq!(imported.decision_parent(), player.decision_parent());
    }
}

fn rebuilt_position(actual: &HypotheticalPosition) -> HypotheticalPosition {
    let graph = actual.engine.semantic_reference_graph(PlayerId(1)).unwrap();
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([85; 16]),
        [85; 32],
        actual.engine.card_pack().clone(),
        &graph,
        &truth(&actual.engine, &graph),
    )
    .expect("continuation root");
    assert_eq!(root.semantic_reference_graph(PlayerId(1)).unwrap(), graph);
    HypotheticalPosition::new(root, 85, bindings)
}

fn assert_target_answers(actual: &HypotheticalPosition) {
    let rebuilt = rebuilt_position(actual);
    let answers = actual.pending_answers(16).expect("native target answers");
    assert_eq!(
        rebuilt.pending_answers(16).expect("root target answers"),
        answers
    );
    for answer in answers.choices {
        let SimulationTransition::Complete {
            position: native, ..
        } = actual
            .fork_after_answer(&answer, 100_000)
            .expect("native target answer")
        else {
            panic!("native target answer did not complete")
        };
        let SimulationTransition::Complete {
            position: restored, ..
        } = rebuilt
            .fork_after_answer(&answer, 100_000)
            .expect("root target answer")
        else {
            panic!("root target answer did not complete")
        };
        assert_eq!(
            restored
                .engine
                .semantic_reference_graph(PlayerId(1))
                .unwrap(),
            native.engine.semantic_reference_graph(PlayerId(1)).unwrap()
        );
        assert_recipient_boundary(&native.engine);
        if native.engine.pending_payment().is_some() {
            assert_payment_root(&native);
        }
    }
}

fn assert_payment_root(actual: &HypotheticalPosition) {
    let rebuilt = rebuilt_position(actual);
    let actions = actual.legal_actions(32).expect("native payment actions");
    assert_eq!(
        rebuilt
            .legal_actions(32)
            .expect("root payment actions")
            .actions,
        actions.actions
    );
    for action in actions.actions {
        let SimulationTransition::Complete {
            position: native, ..
        } = actual.fork_after(&action, 100_000).expect("native payment")
        else {
            panic!("native payment did not complete")
        };
        let SimulationTransition::Complete {
            position: restored, ..
        } = rebuilt.fork_after(&action, 100_000).expect("root payment")
        else {
            panic!("root payment did not complete")
        };
        assert_eq!(
            restored
                .engine
                .semantic_reference_graph(PlayerId(1))
                .unwrap(),
            native.engine.semantic_reference_graph(PlayerId(1)).unwrap()
        );
        assert_recipient_boundary(&native.engine);
    }
}

fn suspended_adventure() -> (MagicEngine, CardPack) {
    let cards = format!("{ADVENTURES}\n{FOREST}\n{ALLY}");
    let pack = CardPack::from_json_lines(&cards).expect("Adventure fixture pack");
    let spell = pack
        .id_for_name("Foundation Warden // Shield the Ally")
        .expect("Adventure spell");
    let forest = pack.id_for_name("Forest").expect("Forest");
    let ally = pack
        .id_for_name("Generic Adventure Ally")
        .expect("target creature");
    let mut engine = MagicEngine::new_puzzle(
        MatchId([83; 16]),
        [83; 32],
        pack.clone(),
        &crate::PuzzleSetup {
            life: [20, 20],
            cards: [
                (spell, ZoneKind::Hand),
                (forest, ZoneKind::Battlefield),
                (ally, ZoneKind::Battlefield),
            ]
            .into_iter()
            .map(|(definition, zone)| crate::PuzzleCard {
                definition,
                owner: PlayerId(1),
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect(),
        },
    )
    .expect("puzzle");
    add_mana(&mut engine, forest);
    suspend_cast(&mut engine);
    (engine, pack)
}

fn add_mana(engine: &mut MagicEngine, forest: vizier_content_magic::CardDefId) {
    let source = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(forest))
        .expect("mana source");
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game")
        .players
        .get_mut(&PlayerId(1))
        .expect("player")
        .mana
        .push(crate::state::ManaUnit {
            kind: crate::state::ManaKind::Green,
            amount: 4.into(),
            source: crate::state::ObjectReference::Live(source),
            produced_by: EventSeq(0),
            restrictions: Vec::new(),
            riders: Vec::new(),
            snow: false,
            cast_only: None,
            expires: crate::state::ManaExpiry::Step,
        });
}

fn suspend_cast(engine: &mut MagicEngine) {
    let object = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let outcome = engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(1),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        },
        MagicCommand::CastSpell { object },
    );
    let MagicOutcome::SuspendedModes(choice) = outcome else {
        panic!("expected Adventure face choice, got {outcome:?}");
    };
    assert_eq!(
        choice.modes,
        [crate::state::ModeId(1), crate::state::ModeId(2)]
    );
}
