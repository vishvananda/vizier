//! Printed mixed Fabricate instances across independent chooser roots.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SemanticQueuedTrigger,
    SimulationError,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CAYTH: &str = "d18a014e-16a0-4641-9546-ff3729437eed";
const AUGMENTER: &str = "1782bfd7-7d8f-4ed2-9d45-ba9adb41e996";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const SOURCES: &str = include_str!("cayth-sources.jsonl");

fn order_boundary() -> MagicEngine {
    let pack = wire_pack(SOURCES);
    let mut rows = vec![
        (CAYTH, A, ZoneKind::Battlefield),
        (AUGMENTER, A, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n((PLAINS, A, ZoneKind::Battlefield), 4));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((PLAINS, player, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([151; 16]),
        [151; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while game
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
        || game
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step
            .is_some()
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    // Cayth entered during puzzle setup, so finish its own Fabricate trigger
    // before casting a creature at sorcery speed.
    for _ in 0..8 {
        if game.pending_value_decision().is_some() {
            id = game.pending_command_id().unwrap().0;
            assert!(matches!(
                choose(&mut game, A, true),
                MagicOutcome::Committed(_)
            ));
            id += 1;
            continue;
        }
        let flow = game.state().active_flow_context().unwrap();
        if flow
            .objects_in(flow.location(ZoneKind::Stack, None).unwrap())
            .unwrap()
            .is_empty()
        {
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    let flow = game.state().active_flow_context().unwrap();
    assert!(
        flow.objects_in(flow.location(ZoneKind::Stack, None).unwrap())
            .unwrap()
            .is_empty(),
        "Cayth entry trigger must finish before the cast"
    );
    tap_mana(&mut game, &mut id, A, PLAINS, 4);
    let creature = object_in(&game, Some(A), ZoneKind::Hand, AUGMENTER);
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: creature },
    );
    finish_payment(&mut game, &mut id, outcome);
    for _ in 0..6 {
        if game.pending_trigger_order_decision().is_some() {
            return game;
        }
        let _ = pass(&mut game, &mut id);
    }
    panic!("both printed and granted Fabricate triggers must await ordering");
}

fn assert_mixed_pending(game: &MagicEngine) {
    let graph = game.semantic_reference_graph(A).expect("chooser's graph");
    let order = graph
        .pending_trigger_order
        .as_ref()
        .expect("visible trigger order");
    assert_eq!(order.decision_player, A);
    assert_eq!(order.queued.len(), 2);
    let mut amounts = Vec::new();
    let mut sources = Vec::new();
    for queued in &order.queued {
        let SemanticQueuedTrigger::Card {
            source,
            announcement,
        } = queued
        else {
            panic!("both Fabricate triggers must have card definitions");
        };
        assert_eq!(announcement.controller, A);
        sources.push(*source);
        let ability = game
            .card_pack()
            .catalog()
            .ability(announcement.definition)
            .unwrap();
        let program = game
            .card_pack()
            .catalog()
            .program(ability.programs.resolution.unwrap())
            .unwrap();
        amounts.push(
            vizier_content_magic::fabricate_program::decode(program).expect("Fabricate program"),
        );
    }
    assert_eq!(
        sources[0], sources[1],
        "both abilities belong to the entrant"
    );
    amounts.sort_unstable();
    assert_eq!(amounts, [1, 2]);
}

fn drive_to_boolean(game: &mut MagicEngine) {
    let mut id = game.pending_command_id().unwrap().0;
    let order = game
        .pending_trigger_order_decision()
        .expect("trigger order");
    assert_eq!(order.authority, A);
    assert_eq!(order.candidates.len(), 2);
    let command = order
        .choose(order.candidates.clone())
        .expect("valid two-trigger permutation");
    assert!(matches!(
        submit(game, &mut id, A, command),
        MagicOutcome::Committed(_)
    ));
    for _ in 0..8 {
        if game.pending_value_decision().is_some() {
            return;
        }
        let _ = pass(game, &mut id);
    }
    panic!("Fabricate boolean choice must be visible");
}

fn choose(game: &mut MagicEngine, player: PlayerId, answer: bool) -> MagicOutcome {
    let decision = game.pending_value_decision().expect("boolean");
    let mut id = game.pending_command_id().unwrap().0;
    submit(
        game,
        &mut id,
        player,
        MagicCommand::ChooseValue {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            value: DecisionValue::Bool(answer),
        },
    )
}

#[test]
fn printed_cayth_mixed_fabricate_reconstructs_chooser_and_observer() {
    let game = order_boundary();
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "Cayth", "trigger ordering");
    }
    assert_mixed_pending(&game);
    let mut chooser = root(&game, A).expect("chooser root at trigger order");
    assert_mixed_pending(&chooser);
    drive_to_boolean(&mut chooser);
    for viewer in [A, B] {
        view_roundtrip_and_root(&chooser, viewer, "Cayth", "Fabricate choice");
    }
    let a_root = root(&chooser, A).expect("chooser can independently reconstruct the choice");
    let pending = a_root
        .pending_value_decision()
        .expect("restored Fabricate choice");
    assert_eq!(pending.authority, A);
    assert!(pending.candidates.contains(&DecisionValue::Bool(true)));
    assert!(pending.candidates.contains(&DecisionValue::Bool(false)));
    match root(&chooser, B) {
        Err(SimulationError::IncompleteKnowledge) => {}
        Ok(mut observer) => {
            if observer.pending_value_decision().is_some() {
                assert!(matches!(
                    choose(&mut observer, B, true),
                    MagicOutcome::Rejected(_)
                ));
            }
        }
        Err(other) => panic!("unexpected observer-root failure: {other:?}"),
    }
    let mut counters = a_root.clone();
    let mut tokens = a_root;
    assert!(matches!(
        choose(&mut counters, A, true),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        choose(&mut tokens, A, false),
        MagicOutcome::Committed(_)
    ));
    let creature = object_in(&counters, None, ZoneKind::Battlefield, AUGMENTER);
    assert!(
        counters
            .current_characteristics(creature)
            .unwrap()
            .power
            .unwrap()
            .get()
            > 2
    );
    let creature = object_in(&tokens, None, ZoneKind::Battlefield, AUGMENTER);
    assert_eq!(
        tokens
            .current_characteristics(creature)
            .unwrap()
            .power
            .unwrap()
            .get(),
        2
    );
    assert!(
        tokens
            .semantic_reference_graph(A)
            .unwrap()
            .battlefield
            .iter()
            .any(|row| row.representation.is_token())
    );

    // Continue the counter branch to the second, independently granted choice.
    let mut id = 3000;
    for _ in 0..8 {
        if counters.pending_value_decision().is_some() {
            break;
        }
        let _ = pass(&mut counters, &mut id);
    }
    assert!(
        counters.pending_value_decision().is_some(),
        "second Fabricate choice"
    );
    for viewer in [A, B] {
        view_roundtrip_and_root(&counters, viewer, "Cayth", "second Fabricate choice");
    }
    let mut resumed = root(&counters, A).expect("chooser root at second choice");
    let decision = resumed.pending_value_decision().unwrap();
    assert_eq!(decision.authority, A);
    assert!(decision.candidates.contains(&DecisionValue::Bool(false)));
    assert!(matches!(
        choose(&mut resumed, A, false),
        MagicOutcome::Committed(_)
    ));
    let creature = object_in(&resumed, None, ZoneKind::Battlefield, AUGMENTER);
    let added = resumed
        .current_characteristics(creature)
        .unwrap()
        .power
        .unwrap()
        .get()
        - 2;
    assert!((1..=2).contains(&added));
    let graph = resumed.semantic_reference_graph(A).unwrap();
    let created = graph
        .battlefield
        .iter()
        .filter(|row| row.representation.is_token())
        .collect::<Vec<_>>();
    assert_eq!(i64::try_from(created.len()).unwrap() + added, 3);
    assert!(
        created
            .iter()
            .all(|row| row.owner == A && row.characteristics.controller == Some(A))
    );
}
