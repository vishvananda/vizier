//! Real printed Case: event-subject identity and solve across recipient roots.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph, tap_mana};
use vizier_core::{ActorId, ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{
    ObjectReference, ObjectRole, PhaseKind, PriorityState, StepKind, TypedValue, ZoneKind,
};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target,
    ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CASE: &str = "68d3084b-0f4b-44a6-8954-6ebaf1db9269";
const CROCODELF: &str = "3ba223b7-743f-4f99-836e-869778fb2e99";
const DETECTIVE: &str = "9ee64b00-6619-451e-bb48-10af107dcb2f";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SWORDS: &str = "b1544f21-7e98-461b-aed5-e748b0168c52";
const DEDUCE: &str = "eeae4161-9f35-45df-8b3c-c55e37f49cd1";

fn fixture(case_owner: PlayerId, detectives: usize, entrant: &str) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("pilfered-proof-sources.jsonl"));
    // In the threshold test the Detectives predate the Case. Cast it
    // normally so those creatures do not also enter under its first ability.
    let case_zone = if detectives == 0 {
        ZoneKind::Battlefield
    } else {
        ZoneKind::Hand
    };
    let mut rows = vec![
        (CASE, case_owner, case_zone),
        (entrant, A, ZoneKind::Hand),
        (SWORDS, A, ZoneKind::Hand),
        (SWORDS, B, ZoneKind::Hand),
        (DEDUCE, A, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n(
        (DETECTIVE, A, ZoneKind::Battlefield),
        detectives,
    ));
    rows.extend(std::iter::repeat_n((PLAINS, A, ZoneKind::Battlefield), 3));
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Battlefield), 8));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 6));
    }
    let cards = rows
        .into_iter()
        .map(|(name, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(name).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([197; 16]),
        [197; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..20 {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            return (game, id);
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("precombat main");
}

fn stack(game: &MagicEngine) -> Vec<ObjectId> {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Stack, None).unwrap())
        .unwrap()
        .to_vec()
}

fn counters(game: &MagicEngine, object: ObjectId) -> i64 {
    game.state()
        .active_flow_context()
        .unwrap()
        .objects()
        .find(|(id, _)| *id == object)
        .unwrap()
        .1
        .counters
        .values()
        .map(|n| n.get())
        .sum()
}

fn cast(game: &mut MagicEngine, id: &mut u64, oracle: &str) {
    let object = object_in(game, Some(A), ZoneKind::Hand, oracle);
    let outcome = submit(game, id, A, MagicCommand::CastSpell { object });
    finish_payment(game, id, outcome);
}

fn pending_entry(case_owner: PlayerId, entrant: &str) -> (MagicEngine, u64) {
    let (mut game, mut id) = fixture(case_owner, 0, entrant);
    let owner_view = game
        .semantic_reference_graph(A)
        .expect("owner's permitted hand");
    let opponent_view = game
        .semantic_reference_graph(B)
        .expect("opponent's permitted hand");
    let hidden = game.card_pack().id_for_oracle(SWORDS).unwrap();
    assert!(
        owner_view
            .recipient_hand
            .iter()
            .any(|row| row.definition == hidden)
    );
    assert!(
        opponent_view
            .recipient_hand
            .iter()
            .any(|row| row.definition == hidden)
    );
    assert!(
        owner_view.visible_other_hands.is_empty(),
        "B's unrevealed hand remains private"
    );
    assert!(
        opponent_view.visible_other_hands.is_empty(),
        "unrevealed hand remains private"
    );
    for player in [A, B] {
        view_roundtrip_and_root(&game, player, "pilfered-proof", "initial");
    }
    tap_mana(&mut game, &mut id, A, PLAINS, 2);
    cast(&mut game, &mut id, entrant);
    for player in [A, B] {
        view_roundtrip_and_root(&game, player, "pilfered-proof", "cast on stack");
    }
    resolve(&mut game, &mut id);
    (game, id)
}

fn assert_subject(game: &MagicEngine) {
    let entrant = object_in(game, None, ZoneKind::Battlefield, DETECTIVE);
    let source = object_in(game, None, ZoneKind::Battlefield, CASE);
    let ids = stack(game);
    assert_eq!(ids.len(), 1, "one untargeted Case trigger");
    let flow = game.state().active_flow_context().unwrap();
    let object = flow.objects().find(|(id, _)| *id == ids[0]).unwrap().1;
    let ObjectRole::StackAbility(ability) = &object.role else {
        panic!("trigger");
    };
    assert_eq!(ability.source, ObjectReference::Live(source));
    assert!(
        ability.choices.target_groups.is_empty(),
        "the event subject is not a target"
    );
    assert!(
        ability
            .captured
            .contains(&TypedValue::Object(ObjectReference::Live(entrant))),
        "capture the actual battlefield successor, not the Case or spell"
    );
}

// Dispatch the recipient-issued action and show that the other recipient cannot use it.
fn recipient_choice(game: &mut MagicEngine, id: &mut u64, command: &MagicCommand) -> MagicOutcome {
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let action = game
        .player_view_action_for_command(&mut projection, A, command)
        .unwrap();
    let bytes = vizier_magic_wire::encode_recipient_action(&action);
    let action = vizier_magic_wire::decode_recipient_action(&bytes).unwrap();
    assert!(
        game.player_view_dispatch(
            &mut ViewerProjection::for_player_view(B, 7),
            &action,
            ActorId(102),
            ClientCommandId(*id)
        )
        .is_err()
    );
    let (meta, bound) = game
        .player_view_dispatch(&mut projection, &action, ActorId(101), ClientCommandId(*id))
        .unwrap();
    assert_eq!(&bound, command);
    let result = game.submit(meta, bound);
    if matches!(result, MagicOutcome::Committed(_)) {
        *id += 1;
        assert!(
            game.player_view_dispatch(&mut projection, &action, ActorId(101), ClientCommandId(*id))
                .is_err(),
            "a consumed choice capability is stale"
        );
    }
    result
}

#[test]
fn printed_entry_subject_and_controls_survive_both_serialized_roots() {
    for (owner, entrant, expected) in [
        (A, DETECTIVE, true),
        (B, DETECTIVE, false),
        (A, MEMNITE, false),
    ] {
        let (game, _) = pending_entry(owner, entrant);
        if expected {
            assert_subject(&game);
        } else {
            assert!(stack(&game).is_empty());
        }
        for viewer in [A, B] {
            view_roundtrip_and_root(&game, viewer, "pilfered-proof", "entry trigger");
            let mut branch = root(&game, viewer).expect("independent serialized recipient root");
            let creature = object_in(&branch, None, ZoneKind::Battlefield, entrant);
            assert_eq!(counters(&branch, creature), 0);
            if expected {
                assert_subject(&branch);
                let mut id = 3000 + u64::from(viewer.0) * 100;
                resolve(&mut branch, &mut id);
                assert_eq!(counters(&branch, creature), 1);
                assert!(stack(&branch).is_empty());
            } else {
                assert_eq!(counters(&branch, creature), 0);
            }
            for recipient in [A, B] {
                view_roundtrip_and_root(&branch, recipient, "pilfered-proof", "entry resolved");
            }
        }
    }
}

#[test]
fn printed_removal_choice_does_not_retarget_the_captured_subject() {
    let (mut game, mut id) = pending_entry(A, DETECTIVE);
    assert_subject(&game);
    tap_mana(&mut game, &mut id, A, PLAINS, 1);
    let spell = object_in(&game, Some(A), ZoneKind::Hand, SWORDS);
    let MagicOutcome::Suspended(choice) = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("Swords must request a target");
    };
    let subject = object_in(&game, None, ZoneKind::Battlefield, DETECTIVE);
    assert!(choice.choose_single(Target::Object(subject)).is_some());
    let case = object_in(&game, None, ZoneKind::Battlefield, CASE);
    assert!(
        choice.choose_single(Target::Object(case)).is_none(),
        "Swords cannot target the enchantment"
    );
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "pilfered-proof", "removal target choice");
    }
    let mut chooser = root(&game, A).expect("target chooser root");
    let subject = object_in(&chooser, None, ZoneKind::Battlefield, DETECTIVE);
    let choice = chooser.pending_target_decision().unwrap();
    let command = choice.choose_single(Target::Object(subject)).unwrap();
    let mut chooser_id = chooser.pending_command_id().unwrap().0;
    let outcome = recipient_choice(&mut chooser, &mut chooser_id, &command);
    finish_payment(&mut chooser, &mut chooser_id, outcome);
    resolve(&mut chooser, &mut chooser_id);
    let exiled = object_in(&chooser, None, ZoneKind::Exile, DETECTIVE);
    assert_ne!(subject, exiled, "zone changes create a new object");
    assert_eq!(stack(&chooser).len(), 1, "original trigger still waits");
    for viewer in [A, B] {
        view_roundtrip_and_root(&chooser, viewer, "pilfered-proof", "subject departed");
        let mut branch = root(&chooser, viewer).expect("departed-subject root");
        let mut branch_id = 4000 + u64::from(viewer.0) * 100;
        resolve(&mut branch, &mut branch_id);
        assert!(stack(&branch).is_empty());
        let exiled = object_in(&branch, None, ZoneKind::Exile, DETECTIVE);
        assert_eq!(
            counters(&branch, exiled),
            0,
            "the new incarnation gets no counter"
        );
        for recipient in [A, B] {
            view_roundtrip_and_root(
                &branch,
                recipient,
                "pilfered-proof",
                "departed trigger resolved",
            );
        }
    }
}

fn at_end(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..100 {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        assert!(
            game.pending_trigger_order_decision().is_none(),
            "only the single Case solve trigger can be due at this threshold"
        );
        if turn.step == Some(StepKind::End) {
            assert!(matches!(flow.flow().priority, PriorityState::Window { .. }));
            return;
        }
        let outcome = if turn.step == Some(StepKind::DeclareAttackers)
            && flow.flow().priority == PriorityState::Unavailable
        {
            submit(
                game,
                id,
                A,
                MagicCommand::DeclareAttackers {
                    attackers: vec![],
                    defender: B,
                    bands: vec![],
                    attacker_defenders: vec![],
                },
            )
        } else if flow.flow().priority == PriorityState::Unavailable {
            submit(
                game,
                id,
                B,
                MagicCommand::DeclareBlockers { blocks: vec![] },
            )
        } else {
            pass(game, id)
        };
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "advance: {outcome:?}"
        );
    }
    panic!("end step");
}

// A restored priority window can already contain a pass. Stop as soon as the
// one expected stack object resolves; an extra pass can advance the turn into
// a step with no priority window.
fn resolve_single(game: &mut MagicEngine, id: &mut u64) {
    let objects = stack(game);
    assert_eq!(objects.len(), 1, "exactly one object must resolve");
    let object = objects[0];
    for _ in 0..2 {
        if !stack(game).contains(&object) {
            return;
        }
        let priority = game
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .priority
            .clone();
        assert!(
            matches!(&priority, PriorityState::Window { .. }),
            "expected priority while resolving {object:?}, got {priority:?}"
        );
        let outcome = pass(game, id);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    assert!(
        !stack(game).contains(&object),
        "the expected stack object did not resolve"
    );
}

// A restored window can belong to either player. Pass only an untouched
// window so that A can cast at the same end step without advancing the turn.
fn give_a_priority(game: &mut MagicEngine, id: &mut u64) {
    let flow = game.state().active_flow_context().unwrap();
    assert_eq!(flow.flow().turn.step, Some(StepKind::End));
    match &flow.flow().priority {
        PriorityState::Window { holder, .. } if *holder == A => return,
        PriorityState::Window { holder, passed, .. } if *holder == B && passed.is_empty() => {}
        priority => panic!("cannot give A priority in this end step: {priority:?}"),
    }
    let outcome = pass(game, id);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let flow = game.state().active_flow_context().unwrap();
    assert_eq!(flow.flow().turn.step, Some(StepKind::End));
    assert!(matches!(
        flow.flow().priority,
        PriorityState::Window { holder, .. } if holder == A
    ));
}

#[test]
fn printed_solve_threshold_changes_investigate_in_both_roots() {
    for detective_count in [2, 3] {
        let (mut game, mut id) = fixture(A, detective_count, BEAR);
        tap_mana(&mut game, &mut id, A, PLAINS, 2);
        cast(&mut game, &mut id, CASE);
        resolve_single(&mut game, &mut id);
        assert!(stack(&game).is_empty());
        at_end(&mut game, &mut id);
        if detective_count == 3 {
            assert_eq!(
                stack(&game).len(),
                1,
                "qualifying end step puts solve on stack"
            );
            for viewer in [A, B] {
                view_roundtrip_and_root(&game, viewer, "pilfered-proof", "solve trigger");
            }
            resolve_single(&mut game, &mut id);
        } else {
            assert!(stack(&game).is_empty(), "two Detectives cannot solve");
        }
        let case = object_in(&game, None, ZoneKind::Battlefield, CASE);
        let flow = game.state().active_flow_context().unwrap();
        let row = flow.objects().find(|(id, _)| *id == case).unwrap().1;
        assert_eq!(
            row.designations
                .iter()
                .any(|d| d.kind == vizier_magic_wire::state::SOLVED_DESIGNATION),
            detective_count == 3,
            "the Case solves only at its printed threshold"
        );
        for viewer in [A, B] {
            view_roundtrip_and_root(&game, viewer, "pilfered-proof", "solve threshold");
            let mut branch = root(&game, viewer).expect("independent solve root");
            let case = object_in(&branch, None, ZoneKind::Battlefield, CASE);
            let flow = branch.state().active_flow_context().unwrap();
            let row = flow.objects().find(|(id, _)| *id == case).unwrap().1;
            assert_eq!(
                row.designations
                    .iter()
                    .any(|d| d.kind == vizier_magic_wire::state::SOLVED_DESIGNATION),
                detective_count == 3,
                "solved designation survives the recipient root"
            );
            let mut branch_id = 5000 + u64::from(viewer.0) * 100;
            give_a_priority(&mut branch, &mut branch_id);
            tap_mana(&mut branch, &mut branch_id, A, ISLAND, 2);
            cast(&mut branch, &mut branch_id, DEDUCE);
            resolve_single(&mut branch, &mut branch_id);
            let graph = branch.semantic_reference_graph(A).unwrap();
            let clues = graph
                .battlefield
                .iter()
                .filter(|row| row.representation.is_token())
                .count();
            assert_eq!(
                clues,
                if detective_count == 3 { 2 } else { 1 },
                "solved replacement adds one Clue"
            );
            for recipient in [A, B] {
                view_roundtrip_and_root(
                    &branch,
                    recipient,
                    "pilfered-proof",
                    "investigate resolved",
                );
            }
        }
    }
}

// Use the printed special action, including its actual payment, for both the
// face-down spell and the later turn-up action.
fn crocodelf_disguise(game: &mut MagicEngine, id: &mut u64, source: ObjectId) {
    let definition = game.card_pack().id_for_oracle(CROCODELF).unwrap();
    let mechanic = game
        .card_pack()
        .catalog()
        .registries
        .mechanics
        .id_for("disguise")
        .unwrap();
    let ordinal = game
        .card_pack()
        .abilities(definition)
        .into_iter()
        .find(|ability| ability.mechanic == mechanic)
        .expect("printed disguise")
        .ordinal;
    let outcome = submit(
        game,
        id,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: ordinal,
            },
        },
    );
    finish_payment(game, id, outcome);
}

fn assert_face_up_subject(game: &MagicEngine, creature: ObjectId) {
    let case = object_in(game, None, ZoneKind::Battlefield, CASE);
    let stack = stack(game);
    assert_eq!(stack.len(), 1, "only the Case triggers on this turn-up");
    let flow = game.state().active_flow_context().unwrap();
    let row = flow.objects().find(|(id, _)| *id == stack[0]).unwrap().1;
    let ObjectRole::StackAbility(ability) = &row.role else {
        panic!("Case trigger")
    };
    assert_eq!(ability.source, ObjectReference::Live(case));
    assert!(ability.choices.target_groups.is_empty());
    assert!(
        ability
            .captured
            .contains(&TypedValue::Object(ObjectReference::Live(creature)))
    );
}

#[test]
fn printed_face_up_subject_continues_in_both_recipient_roots() {
    let (mut game, mut id) = fixture(A, 0, CROCODELF);
    tap_mana(&mut game, &mut id, A, ISLAND, 8);
    let hand = object_in(&game, Some(A), ZoneKind::Hand, CROCODELF);
    crocodelf_disguise(&mut game, &mut id, hand);
    resolve(&mut game, &mut id);
    let facedown = object_in(&game, None, ZoneKind::Battlefield, CROCODELF);
    assert!(
        stack(&game).is_empty(),
        "face-down entrant is not a Detective"
    );
    let definition = game.card_pack().id_for_oracle(CROCODELF).unwrap();
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "pilfered-proof", "face-down before turn-up");
        root_with_graph(&game, viewer, |graph| {
            let hidden: Vec<_> = graph
                .battlefield
                .iter()
                .filter(|row| row.representation.is_face_down())
                .collect();
            assert_eq!(hidden.len(), 1);
            assert_eq!(
                hidden[0].representation.card_definition(),
                if viewer == A { Some(definition) } else { None }
            );
            assert!(
                graph.visible_other_hands.is_empty(),
                "unrelated hands stay private"
            );
        })
        .expect("decoded face-down root");
    }
    crocodelf_disguise(&mut game, &mut id, facedown);
    let creature = object_in(&game, None, ZoneKind::Battlefield, CROCODELF);
    assert_eq!(
        creature, facedown,
        "turning face up does not change identity"
    );
    assert_face_up_subject(&game, creature);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "pilfered-proof", "face-up trigger");
        let mut branch = root(&game, viewer).expect("decoded independent face-up root");
        let subject = object_in(&branch, None, ZoneKind::Battlefield, CROCODELF);
        assert_face_up_subject(&branch, subject);
        assert_eq!(counters(&branch, subject), 0);
        let mut branch_id = 6000 + u64::from(viewer.0) * 100;
        resolve(&mut branch, &mut branch_id);
        assert_eq!(counters(&branch, subject), 1);
        assert!(stack(&branch).is_empty());
        for recipient in [A, B] {
            view_roundtrip_and_root(
                &branch,
                recipient,
                "pilfered-proof",
                "face-up counter resolved",
            );
        }
    }

    // Exile the exact face-up object while its untargeted trigger waits.
    // The trigger must not follow it to its new incarnation.
    tap_mana(&mut game, &mut id, A, PLAINS, 1);
    let sword = object_in(&game, Some(A), ZoneKind::Hand, SWORDS);
    let MagicOutcome::Suspended(choice) = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: sword },
    ) else {
        panic!("Swords target choice")
    };
    let command = choice.choose_single(Target::Object(creature)).unwrap();
    let outcome = recipient_choice(&mut game, &mut id, &command);
    finish_payment(&mut game, &mut id, outcome);
    resolve(&mut game, &mut id);
    let exiled = object_in(&game, None, ZoneKind::Exile, CROCODELF);
    assert_ne!(creature, exiled);
    assert_eq!(stack(&game).len(), 1);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "pilfered-proof", "face-up subject departed");
        let mut branch = root(&game, viewer).expect("decoded departed-subject root");
        let mut branch_id = 7000 + u64::from(viewer.0) * 100;
        resolve(&mut branch, &mut branch_id);
        assert!(stack(&branch).is_empty());
        let exiled = object_in(&branch, None, ZoneKind::Exile, CROCODELF);
        assert_eq!(
            counters(&branch, exiled),
            0,
            "new incarnation receives no counter"
        );
        for recipient in [A, B] {
            view_roundtrip_and_root(
                &branch,
                recipient,
                "pilfered-proof",
                "face-up departed trigger resolved",
            );
        }
    }
}
