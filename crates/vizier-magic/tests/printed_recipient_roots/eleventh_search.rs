//! Chapter I decisions issued after a real Saga cast and serialized roots.
use super::*;
use vizier_magic_wire::{CommandRejection, ObjectGroupChoiceKind, SimulationError};

fn issued(
    game: &mut MagicEngine,
    player: PlayerId,
    command: &MagicCommand,
    id: ClientCommandId,
) -> MagicOutcome {
    let fence = game.player_view_fence();
    let mut projection = ViewerProjection::for_player_view(player, 7);
    let action = game
        .player_view_action_for_command(&mut projection, player, command)
        .unwrap();
    let action = vizier_magic_wire::decode_recipient_action(
        &vizier_magic_wire::encode_recipient_action(&action),
    )
    .unwrap();
    let opponent = if player == A { B } else { A };
    let before = game.state().clone();
    assert!(
        game.player_view_dispatch_at(
            &fence,
            &mut ViewerProjection::for_player_view(opponent, 7),
            &action,
            ActorId(100 + u64::from(opponent.0)),
            id,
        )
        .is_err()
    );
    assert_eq!(game.state(), &before);
    let (meta, bound) = game
        .player_view_dispatch_at(
            &fence,
            &mut projection,
            &action,
            ActorId(100 + u64::from(player.0)),
            id,
        )
        .unwrap();
    assert_eq!(&bound, command);
    let outcome = game.submit(meta, bound);
    if !matches!(outcome, MagicOutcome::Rejected(_)) {
        let after = game.state().clone();
        assert!(
            game.player_view_dispatch_at(
                &fence,
                &mut projection,
                &action,
                ActorId(100 + u64::from(player.0)),
                id,
            )
            .is_err(),
            "a previously issued action must expire"
        );
        assert_eq!(game.state(), &after);
    }
    outcome
}

fn chapter_one() -> MagicEngine {
    let (mut game, mut id) = funded();
    let saga = object_in(&game, Some(A), ZoneKind::Hand, SAGA);
    let out = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: saga },
    );
    finish_payment(&mut game, &mut id, out);
    for _ in 0..2 {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    saga_has_first_lore(&game);
    game
}

#[test]
fn printed_eleventh_search_issued_from_both_serialized_roots() {
    let native = chapter_one();
    for origin in [A, B] {
        let mut game = root(&native, origin).expect("serialized chapter-I stack root");
        for number in 0..2 {
            let PriorityState::Window { holder, .. } =
                game.state().active_flow_context().unwrap().flow().priority
            else {
                panic!("priority")
            };
            let outcome = issued(
                &mut game,
                holder,
                &MagicCommand::PassPriority,
                ClientCommandId(20000 + number),
            );
            if number == 0 {
                assert!(matches!(outcome, MagicOutcome::Committed(_)));
            } else {
                assert!(
                    matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)),
                    "search decision: {outcome:?}"
                );
            }
        }
        for viewer in [A, B] {
            view_roundtrip_and_root(
                &game,
                viewer,
                "The Eleventh Hour",
                "private chapter-I search",
            );
        }
        assert!(matches!(
            root(&game, B),
            Err(SimulationError::IncompleteKnowledge)
        ));
        let chooser = root(&game, A).expect("chooser's serialized search root");
        let doctor = object_in(&chooser, Some(A), ZoneKind::Library, DOCTOR);
        let island = object_in(&chooser, Some(A), ZoneKind::Library, ISLAND);
        let opponent_doctor = object_in(&chooser, Some(B), ZoneKind::Library, DOCTOR);
        let decision = chooser
            .pending_object_group_decision()
            .expect("Doctor selection");
        assert_eq!(decision.player, A);
        assert_eq!(decision.authority, A);
        assert_eq!(decision.kind, ObjectGroupChoiceKind::LibrarySelection);
        assert_eq!((decision.minimum, decision.maximum), (0, 1));
        assert!(!decision.ordered);
        assert!(decision.candidates.contains(&doctor));
        assert!(!decision.candidates.contains(&island));
        assert!(!decision.candidates.contains(&opponent_doctor));
        assert!(decision.choose(vec![island]).is_none());
        assert!(decision.choose(vec![opponent_doctor]).is_none());
        for object in [island, opponent_doctor] {
            let mut rejected = chooser.clone();
            let decision = rejected.pending_object_group_decision().unwrap();
            let command = MagicCommand::ChooseObjectGroup {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                objects: vec![object],
            };
            let before = rejected.state().clone();
            let mut id = rejected.pending_command_id().unwrap().0;
            assert!(matches!(
                submit(&mut rejected, &mut id, A, command),
                MagicOutcome::Rejected(CommandRejection::IllegalObjectDecision)
            ));
            assert_eq!(rejected.state(), &before);
        }
        for find in [false, true] {
            let mut branch = chooser.clone();
            let decision = branch.pending_object_group_decision().unwrap();
            let answer = decision
                .choose(if find { vec![doctor] } else { Vec::new() })
                .expect("legal search selection");
            let id = branch.pending_command_id().unwrap();
            let outcome = issued(&mut branch, A, &answer, id);
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "search continuation: {outcome:?}"
            );
            if find {
                object_in(&branch, Some(A), ZoneKind::Hand, DOCTOR);
            } else {
                object_in(&branch, Some(A), ZoneKind::Library, DOCTOR);
            }
            object_in(&branch, Some(B), ZoneKind::Library, DOCTOR);
            for viewer in [A, B] {
                view_roundtrip_and_root(&branch, viewer, "The Eleventh Hour", "search completed");
            }
        }
    }
}

const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

// The lands fund actual printed spells; the copied creature is cast, not inserted
// into the battlefield or into a fabricated chapter-III state.
fn chapter_three_setup() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("eleventh_sources.jsonl"));
    let mut rows = vec![
        (SAGA, A, ZoneKind::Hand),
        (BEAR, A, ZoneKind::Hand),
        (DOCTOR, A, ZoneKind::Library),
        (DOCTOR, B, ZoneKind::Library),
    ];
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Battlefield), 4));
    rows.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Battlefield), 2));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((ISLAND, player, ZoneKind::Library), 8));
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
        MatchId([235; 16]),
        [235; 32],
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
    tap_mana(&mut game, &mut id, A, ISLAND, 4);
    (game, id)
}

fn issued_step(
    game: &mut MagicEngine,
    id: &mut u64,
    player: PlayerId,
    command: &MagicCommand,
) -> MagicOutcome {
    let outcome = issued(game, player, command, ClientCommandId(*id));
    if matches!(outcome, MagicOutcome::Committed(_)) {
        *id += 1;
    }
    outcome
}

fn issued_payment(game: &mut MagicEngine, id: &mut u64, outcome: MagicOutcome) {
    match outcome {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            *id = game.pending_command_id().unwrap().0;
            let result = crate::common::issued_payment(game, &payment, ClientCommandId(*id));
            *id += 1;
            assert!(
                matches!(result, MagicOutcome::Committed(_)),
                "payment: {result:?}"
            );
        }
        other => panic!("cast or payment: {other:?}"),
    }
}

fn issued_pass(game: &mut MagicEngine, id: &mut u64) -> MagicOutcome {
    let PriorityState::Window { holder, .. } =
        game.state().active_flow_context().unwrap().flow().priority
    else {
        panic!(
            "expected a priority window, got {:?}",
            game.state().active_flow_context().unwrap().flow().priority
        )
    };
    issued_step(game, id, holder, &MagicCommand::PassPriority)
}

fn assert_bear_copy(game: &MagicEngine) {
    let catalog = game.card_pack().catalog();
    let bear_type = catalog.registries.subtypes.id_for("Bear").unwrap();
    let alien = catalog.registries.subtypes.id_for("Alien").unwrap();
    let legendary = catalog.registries.supertypes.id_for("Legendary").unwrap();
    let bear = object_in(game, None, ZoneKind::Battlefield, BEAR);
    let original = game.current_characteristics(bear).unwrap();
    assert!(original.type_line.subtypes.contains(&bear_type));
    assert!(!original.type_line.subtypes.contains(&alien));
    let flow = game.state().active_flow_context().unwrap();
    let objects = flow
        .objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
        .unwrap();
    let copies = objects
        .iter()
        .copied()
        .filter(|object| {
            game.current_characteristics(*object)
                .unwrap()
                .type_line
                .subtypes
                .contains(&alien)
        })
        .collect::<Vec<_>>();
    assert_eq!(copies.len(), 1, "one Alien copy");
    let token = flow
        .objects()
        .find(|(object, _)| *object == copies[0])
        .unwrap()
        .1;
    assert!(token.counters.is_empty(), "the copy has no counters");
    let copy = game.current_characteristics(copies[0]).unwrap();
    assert_eq!(copy.type_line.subtypes.len(), 1);
    assert!(copy.type_line.subtypes.contains(&alien));
    assert!(!copy.type_line.subtypes.contains(&bear_type));
    assert_eq!(copy.type_line.card_types, original.type_line.card_types);
    assert!(copy.type_line.supertypes.contains(&legendary));
    assert_eq!(
        (copy.power, copy.toughness),
        (original.power, original.toughness)
    );
}

#[test]
fn printed_eleventh_chapter_three_replaces_bear_with_alien_from_both_recipient_roots() {
    use vizier_magic_wire::Target;
    use vizier_magic_wire::state::StepKind;

    let (native, _) = chapter_three_setup();
    for viewer in [A, B] {
        view_roundtrip_and_root(&native, viewer, "The Eleventh Hour", "chapter III setup");
    }
    let mut game = root(&native, A).expect("caster root");
    let mut id = 30000;
    let saga = object_in(&game, Some(A), ZoneKind::Hand, SAGA);
    let out = issued_step(
        &mut game,
        &mut id,
        A,
        &MagicCommand::CastSpell { object: saga },
    );
    issued_payment(&mut game, &mut id, out);
    for _ in 0..2 {
        let out = issued_pass(&mut game, &mut id);
        assert!(
            matches!(out, MagicOutcome::Committed(_)),
            "Saga cast: {out:?}"
        );
    }
    saga_has_first_lore(&game);
    assert!(matches!(
        issued_pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    let search = issued_pass(&mut game, &mut id);
    assert!(
        matches!(search, MagicOutcome::SuspendedObjectGroup(_)),
        "chapter I search: {search:?}"
    );
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "The Eleventh Hour", "chapter I search");
    }
    assert!(matches!(
        root(&game, B),
        Err(SimulationError::IncompleteKnowledge)
    ));
    let mut game = root(&game, A).expect("search authority root");
    let search = game.pending_object_group_decision().unwrap();
    assert_eq!(search.player, A);
    assert_eq!(
        search.kind,
        vizier_magic_wire::ObjectGroupChoiceKind::LibrarySelection
    );
    let answer = search
        .choose(Vec::new())
        .expect("decline library search result");
    id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued_step(&mut game, &mut id, A, &answer),
        MagicOutcome::Committed(_)
    ));

    // Pay with the two Forests explicitly; neither payment depends on an autotap tie-break.
    tap_mana(&mut game, &mut id, A, FOREST, 2);
    let bear = object_in(&game, Some(A), ZoneKind::Hand, BEAR);
    let out = issued_step(
        &mut game,
        &mut id,
        A,
        &MagicCommand::CastSpell { object: bear },
    );
    issued_payment(&mut game, &mut id, out);
    for _ in 0..2 {
        assert!(matches!(
            issued_pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    object_in(&game, None, ZoneKind::Battlefield, BEAR);

    // Empty attacks allow the actual turn engine to advance through both intervening turns.
    let mut combats = 0;
    let mut target_pending = false;
    for _ in 0..200 {
        let flow = game.state().active_flow_context().unwrap();
        if game.pending_target_decision().is_some() {
            target_pending = true;
            break;
        }
        if flow.flow().priority == PriorityState::Unavailable
            && flow.flow().turn.step == Some(StepKind::DeclareBlockers)
        {
            let active = flow.flow().turn.player.active().unwrap();
            let defender = if active == A { B } else { A };
            let out = issued_step(
                &mut game,
                &mut id,
                defender,
                &MagicCommand::DeclareBlockers { blocks: vec![] },
            );
            assert!(
                matches!(out, MagicOutcome::Committed(_)),
                "declaring no blockers: {out:?}"
            );
            continue;
        }
        let unavailable_attack = flow.flow().priority == PriorityState::Unavailable
            && flow.flow().turn.step == Some(StepKind::DeclareAttackers);
        if unavailable_attack {
            let attacker = if combats % 2 == 0 { A } else { B };
            let defender = if attacker == A { B } else { A };
            let out = issued_step(
                &mut game,
                &mut id,
                attacker,
                &MagicCommand::DeclareAttackers {
                    attacker_defenders: Vec::new(),
                    attackers: Vec::new(),
                    defender,
                    bands: Vec::new(),
                },
            );
            assert!(
                matches!(out, MagicOutcome::Committed(_)),
                "empty attack: {out:?}"
            );
            combats += 1;
            continue;
        }
        let out = issued_pass(&mut game, &mut id);
        if matches!(out, MagicOutcome::Suspended(_)) {
            target_pending = true;
            break;
        }
        assert!(
            matches!(out, MagicOutcome::Committed(_)),
            "turn progression: {out:?}"
        );
    }
    assert!(target_pending, "chapter III target decision");
    assert_eq!(combats, 4, "two complete turn cycles after chapter I");
    let saga = object_in(&game, None, ZoneKind::Battlefield, SAGA);
    let flow = game.state().active_flow_context().unwrap();
    let saga_row = flow
        .objects()
        .find(|(object, _)| *object == saga)
        .unwrap()
        .1;
    assert_eq!(saga_row.counters.values().map(|n| n.get()).sum::<i64>(), 3);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "The Eleventh Hour", "chapter III target");
    }
    let mut chooser = root(&game, A).expect("chapter III authority root");
    let bear = object_in(&chooser, None, ZoneKind::Battlefield, BEAR);
    let saga = object_in(&chooser, None, ZoneKind::Battlefield, SAGA);
    let choice = chooser.pending_target_decision().unwrap();
    assert!(choice.choose_single(Target::Object(saga)).is_none());
    let answer = choice
        .choose_single(Target::Object(bear))
        .expect("Bear is legal");
    let mut chooser_id = chooser.pending_command_id().unwrap().0;
    let out = issued_step(&mut chooser, &mut chooser_id, A, &answer);
    assert!(
        matches!(out, MagicOutcome::Committed(_)),
        "chapter III target: {out:?}"
    );
    for viewer in [A, B] {
        view_roundtrip_and_root(
            &chooser,
            viewer,
            "The Eleventh Hour",
            "chapter III on stack",
        );
    }
    for viewer in [A, B] {
        let mut branch = root(&chooser, viewer).expect("chapter III independent stack root");
        let mut branch_id = 40000 + u64::from(viewer.0) * 100;
        for _ in 0..2 {
            let out = issued_pass(&mut branch, &mut branch_id);
            assert!(
                matches!(out, MagicOutcome::Committed(_)),
                "chapter III resolution: {out:?}"
            );
        }
        assert_bear_copy(&branch);
        for recipient in [A, B] {
            view_roundtrip_and_root(
                &branch,
                recipient,
                "The Eleventh Hour",
                "chapter III resolved",
            );
            let decoded = root(&branch, recipient).expect("resolved independent root");
            assert_bear_copy(&decoded);
        }
    }
}
