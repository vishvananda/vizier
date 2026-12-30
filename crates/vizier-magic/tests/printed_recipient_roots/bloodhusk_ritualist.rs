//! Printed multikicker entry and private discard through recipient roots.
use crate::common::{issued_payment, region, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, PlayerId};
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::state::{PhaseKind, PriorityState, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PuzzleCard, PuzzleSetup,
    SemanticLocation, SemanticRegionHandle, Target, ViewerProjection, VisibleActionKind,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const RITUALIST: &str = "93e1d3a6-e12f-4a0a-be0f-fbf568d89f1a";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const SOURCE: &str = concat!(
    include_str!("nightshade_assassin_sources.jsonl"),
    "\n",
    r#"{"id":"31ae4ee7-c540-4e32-95a4-6a2e7def094f","oracle_id":"93e1d3a6-e12f-4a0a-be0f-fbf568d89f1a","name":"Bloodhusk Ritualist","original_set_codes":[],"layout":"normal","mana_cost":"{2}{B}","type_line":"Creature — Vampire Shaman","oracle_text":"Multikicker {B} (You may pay an additional {B} any number of times as you cast this spell.)\nWhen this creature enters, target opponent discards a card for each time it was kicked.","power":"2","toughness":"2","loyalty":null,"defense":null,"keywords":["Multikicker"],"produced_mana":null,"colors":["B"],"color_identity":["B"],"color_indicator":null,"games":["paper"],"set":"c17","collector_number":"101","scryfall_uri":null,"all_parts":[],"card_faces":[]}"#,
    "\n"
);

fn fixture() -> MagicEngine {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (RITUALIST, A, ZoneKind::Hand),
        (SWAMP, B, ZoneKind::Hand),
        (FOREST, B, ZoneKind::Hand),
        (BEAR, B, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n((SWAMP, A, ZoneKind::Battlefield), 5));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((SWAMP, player, ZoneKind::Library), 4));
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
    MagicEngine::new_puzzle(
        MatchId([167; 16]),
        [167; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn decoded_graph(
    game: &MagicEngine,
    viewer: PlayerId,
) -> vizier_magic_wire::SemanticReferenceGraph {
    let cursor = ObservationCursor::new(
        StreamScope {
            session: game.match_id().0,
            recipient: viewer,
            rules: game.card_pack().ruleset().hash(),
            content: game.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
    let view = game
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap();
    let bytes = vizier_magic_wire::encode_player_view(&view).unwrap();
    let decoded = vizier_magic_wire::decode_player_view(&bytes, game.card_pack()).unwrap();
    assert_eq!(decoded, view);
    decoded.recipient().graph().clone()
}

fn assert_cast_offer(game: &MagicEngine, viewer: PlayerId) {
    let cursor = ObservationCursor::new(
        StreamScope {
            session: game.match_id().0,
            recipient: viewer,
            rules: game.card_pack().ruleset().hash(),
            content: game.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
    let view = game
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap();
    let decoded = vizier_magic_wire::decode_player_view(
        &vizier_magic_wire::encode_player_view(&view).unwrap(),
        game.card_pack(),
    )
    .unwrap();
    assert_eq!(decoded, view);
    let ritualist = object_in(game, Some(A), ZoneKind::Hand, RITUALIST);
    let offers = decoded
        .view()
        .actions
        .iter()
        .filter(|offer| {
            offer.kind == VisibleActionKind::CastSpell
                && offer.source.and_then(|handle| projection.resolve(handle)) == Some(ritualist)
        })
        .count();
    assert_eq!(offers, usize::from(viewer == A), "cast offer visibility");
    if viewer == B {
        assert!(decoded.recipient().graph().visible_other_hands.is_empty());
    }
}

fn public_counts(game: &MagicEngine) -> [usize; 4] {
    [
        region(game, A, ZoneKind::Hand).len(),
        region(game, B, ZoneKind::Hand).len(),
        region(game, A, ZoneKind::Graveyard).len(),
        region(game, B, ZoneKind::Graveyard).len(),
    ]
}

// Branch before every command: each viewer receives a newly decoded view and
// its own reconstruction. A private wait may admit only its chooser's root.
fn step(
    game: &mut MagicEngine,
    id: &mut u64,
    player: PlayerId,
    command: impl Fn(&MagicEngine) -> MagicCommand,
    stage: &str,
) -> MagicOutcome {
    let mut outcomes = Vec::new();
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "bloodhusk-ritualist", stage);
        if let Ok(mut branch) = root(game, viewer) {
            let cmd = command(&branch);
            let mut projection = ViewerProjection::for_player_view(player, 7);
            let action = branch
                .player_view_action_for_command(&mut projection, player, &cmd)
                .expect("acting recipient can bind the command");
            let bytes = vizier_magic_wire::encode_recipient_action(&action);
            let decoded = vizier_magic_wire::decode_recipient_action(&bytes).unwrap();
            assert_eq!(decoded, action);
            let other = if player == A { B } else { A };
            let bid = branch.pending_command_id().map_or(*id, |value| value.0);
            let fence = branch.player_view_fence();
            assert!(
                branch
                    .player_view_dispatch_at(
                        &fence,
                        &mut ViewerProjection::for_player_view(other, 7),
                        &decoded,
                        ActorId(100 + u64::from(other.0)),
                        ClientCommandId(bid)
                    )
                    .is_err()
            );
            let (meta, bound) = branch
                .player_view_dispatch_at(
                    &fence,
                    &mut projection,
                    &decoded,
                    ActorId(100 + u64::from(player.0)),
                    ClientCommandId(bid),
                )
                .unwrap();
            assert_eq!(bound, cmd);
            let result = branch.submit(meta, bound);
            outcomes.push((std::mem::discriminant(&result), public_counts(&branch)));
        } else {
            assert_ne!(viewer, player, "acting player needs a root at {stage}");
        }
    }
    if let Some(pending) = game.pending_command_id() {
        *id = pending.0;
    }
    let cmd = command(game);
    let result = submit(game, id, player, cmd);
    for branch in outcomes {
        assert_eq!(
            branch,
            (std::mem::discriminant(&result), public_counts(game)),
            "{stage}"
        );
    }
    result
}

fn pass(game: &mut MagicEngine, id: &mut u64) -> MagicOutcome {
    let PriorityState::Window { holder, .. } =
        game.state().active_flow_context().unwrap().flow().priority
    else {
        panic!("priority window")
    };
    step(game, id, holder, |_| MagicCommand::PassPriority, "priority")
}

fn to_main(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..20 {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            return;
        }
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    panic!("main phase");
}

fn cast(game: &mut MagicEngine, id: &mut u64, kicks: usize) {
    for viewer in [A, B] {
        assert_cast_offer(game, viewer);
    }
    let cast = |g: &MagicEngine| MagicCommand::CastSpell {
        object: object_in(g, Some(A), ZoneKind::Hand, RITUALIST),
    };
    let command = cast(game);
    assert!(
        game.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(A, 7),
            A,
            &command
        )
        .is_ok()
    );
    assert!(
        game.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(B, 7),
            B,
            &command
        )
        .is_err()
    );
    let result = step(game, id, A, cast, "cast");
    assert!(
        matches!(result, MagicOutcome::SuspendedPayment(_)),
        "{result:?}"
    );
    for _ in 0..kicks {
        let result = step(
            game,
            id,
            A,
            |g| {
                let p = g.pending_payment().unwrap();
                MagicCommand::ChoosePayment {
                    decision_id: p.id,
                    decision_revision: p.expected_revision,
                    choice: ManaPaymentChoice::Kick,
                }
            },
            "elect-kicker",
        );
        assert!(
            matches!(result, MagicOutcome::SuspendedPayment(_)),
            "{result:?}"
        );
    }
    // Test the recipient planner on independently decoded roots, and use the
    // ordinary authoritative auto-payment on the native path.
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "bloodhusk-ritualist", "payment");
        if let Ok(mut branch) = root(game, viewer) {
            let payment = branch.pending_payment().unwrap();
            let bid = branch.pending_command_id().unwrap();
            assert!(matches!(
                issued_payment(&mut branch, &payment, bid),
                MagicOutcome::Committed(_)
            ));
        } else {
            assert_ne!(viewer, A);
        }
    }
    let p = game.pending_payment().unwrap();
    *id = game.pending_command_id().unwrap().0;
    let result = submit(
        game,
        id,
        A,
        MagicCommand::ChoosePayment {
            decision_id: p.id,
            decision_revision: p.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    );
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
}

fn select_target(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..8 {
        if game.pending_target_decision().is_some() {
            break;
        }
        let result = pass(game, id);
        assert!(
            matches!(
                result,
                MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
            ),
            "{result:?}"
        );
    }
    let choice = game
        .pending_target_decision()
        .expect("entry trigger target");
    assert_eq!(choice.player, A);
    assert!(choice.choose_single(Target::Player(A)).is_none());
    assert!(choice.choose_single(Target::Player(B)).is_some());
    let result = step(
        game,
        id,
        A,
        |g| {
            g.pending_target_decision()
                .unwrap()
                .choose_single(Target::Player(B))
                .unwrap()
        },
        "entry-target",
    );
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
}

fn discard(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..8 {
        if game.pending_object_group_decision().is_some()
            || game.pending_object_choice_decision().is_some()
        {
            break;
        }
        let result = pass(game, id);
        assert!(
            matches!(
                result,
                MagicOutcome::Committed(_)
                    | MagicOutcome::SuspendedObjectGroup(_)
                    | MagicOutcome::SuspendedObjectChoice(_)
            ),
            "{result:?}"
        );
    }
    let owner = decoded_graph(game, B);
    let observer = decoded_graph(game, A);
    assert!(observer.visible_other_hands.is_empty());
    if let Some(choice) = &owner.pending_object_group {
        assert_eq!(choice.decision_player, B);
        assert!(!choice.candidates.is_empty());
        if let Some(redacted) = &observer.pending_object_group {
            assert!(redacted.candidates.is_empty());
        }
    } else {
        let choice = owner
            .pending_object_choice
            .as_ref()
            .expect("private discard prompt");
        assert_eq!(choice.decision_player, B);
        assert!(!choice.candidates.is_empty());
        if let Some(redacted) = &observer.pending_object_choice {
            assert!(redacted.candidates.is_empty());
        }
    }
    let mut invalid = game.clone();
    let battlefield = object_in(&invalid, None, ZoneKind::Battlefield, SWAMP);
    let wrong = if let Some(choice) = invalid.pending_object_group_decision() {
        MagicCommand::ChooseObjectGroup {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            objects: vec![battlefield],
        }
    } else {
        let choice = invalid.pending_object_choice_decision().unwrap();
        MagicCommand::ChooseObject {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            object: battlefield,
        }
    };
    let before = invalid.state().canonical_hash();
    let mut invalid_id = invalid.pending_command_id().unwrap().0;
    assert!(matches!(
        submit(&mut invalid, &mut invalid_id, B, wrong.clone()),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(invalid.state().canonical_hash(), before);
    assert!(matches!(
        submit(&mut invalid, &mut invalid_id, A, wrong),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(invalid.state().canonical_hash(), before);
    for oracle in [SWAMP, FOREST] {
        if region(game, B, ZoneKind::Graveyard).len() == 2 {
            break;
        }
        let result = step(
            game,
            id,
            B,
            |g| {
                let selected = object_in(g, Some(B), ZoneKind::Hand, oracle);
                if let Some(choice) = g.pending_object_group_decision() {
                    let mut selected_cards = vec![selected];
                    if choice.minimum == 2 {
                        selected_cards.push(object_in(g, Some(B), ZoneKind::Hand, FOREST));
                    }
                    choice.choose(selected_cards).unwrap()
                } else {
                    g.pending_object_choice_decision()
                        .unwrap()
                        .choose(selected)
                        .unwrap()
                }
            },
            "discard",
        );
        assert!(
            matches!(
                result,
                MagicOutcome::Committed(_)
                    | MagicOutcome::SuspendedObjectGroup(_)
                    | MagicOutcome::SuspendedObjectChoice(_)
            ),
            "{result:?}"
        );
    }
    object_in(game, Some(B), ZoneKind::Graveyard, SWAMP);
    object_in(game, Some(B), ZoneKind::Graveyard, FOREST);
    object_in(game, Some(B), ZoneKind::Hand, BEAR);
    assert_eq!(region(game, B, ZoneKind::Hand).len(), 1);
    assert_eq!(region(game, B, ZoneKind::Graveyard).len(), 2);
}

#[test]
fn printed_bloodhusk_two_kicks_target_and_private_discard() {
    let mut game = fixture();
    let mut id = 1;
    to_main(&mut game, &mut id);
    cast(&mut game, &mut id, 2);
    select_target(&mut game, &mut id);
    discard(&mut game, &mut id);
    object_in(&game, None, ZoneKind::Battlefield, RITUALIST);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "bloodhusk-ritualist", "resolved");
    }
}

#[test]
fn printed_bloodhusk_zero_kicks_keeps_the_targeted_hand() {
    let mut game = fixture();
    let mut id = 1;
    to_main(&mut game, &mut id);
    cast(&mut game, &mut id, 0);
    select_target(&mut game, &mut id);
    for _ in 0..2 {
        let result = pass(&mut game, &mut id);
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    }
    assert!(game.pending_object_group_decision().is_none());
    assert!(game.pending_object_choice_decision().is_none());
    assert_eq!(region(&game, B, ZoneKind::Hand).len(), 3);
    assert!(region(&game, B, ZoneKind::Graveyard).is_empty());
    object_in(&game, None, ZoneKind::Battlefield, RITUALIST);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "bloodhusk-ritualist", "zero-resolved");
    }
}
