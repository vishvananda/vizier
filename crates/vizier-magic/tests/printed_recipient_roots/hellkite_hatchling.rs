//! Printed devour, its exact source and unrelated counters in recipient roots.
use crate::common::{
    PublicWait, issued, issued_payment, pass, region, view_roundtrip_and_root,
    view_roundtrip_public_wait, wire_pack,
};
use crate::knight::{object_in, root};
use vizier_core::{ActorId, ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{CounterKindId, ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, PuzzleCard, PuzzleSetup,
    Target, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const HATCHLING: &str = "17b1094f-be67-465c-a91e-4010113bb352";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const PREPARATIONS: &str = "8432729e-5fd4-4661-8b79-e41b1d03eb7b";

fn fixture() -> MagicEngine {
    let pack = wire_pack(include_str!("hellkite_hatchling_sources.jsonl"));
    let mut rows = vec![
        (HATCHLING, A, ZoneKind::Hand, 0),
        (HATCHLING, B, ZoneKind::Battlefield, 1),
        (BEAR, A, ZoneKind::Battlefield, 0),
        (BEAR, A, ZoneKind::Battlefield, 0),
        (PREPARATIONS, A, ZoneKind::Hand, 0),
    ];
    rows.extend(std::iter::repeat_n(
        (MOUNTAIN, A, ZoneKind::Battlefield, 0),
        2,
    ));
    rows.extend(std::iter::repeat_n(
        (FOREST, A, ZoneKind::Battlefield, 0),
        4,
    ));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (FOREST, player, ZoneKind::Library, 0),
            4,
        ));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone, plus_one_counters)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters,
            attached_to: None,
        })
        .collect();
    MagicEngine::new_puzzle(
        MatchId([164; 16]),
        [164; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn views(game: &MagicEngine, stage: &str) {
    for player in [A, B] {
        view_roundtrip_and_root(game, player, "Hellkite Hatchling", stage);
    }
}

fn devour_views(game: &MagicEngine, stage: &str) {
    for player in [A, B] {
        view_roundtrip_public_wait(
            game,
            player,
            "Hellkite Hatchling",
            stage,
            PublicWait::Devour,
        );
    }
}

fn hatchling(game: &MagicEngine, controller: PlayerId) -> ObjectId {
    let definition = game.card_pack().id_for_oracle(HATCHLING).unwrap();
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
        .unwrap()
        .iter()
        .copied()
        .find(|object| {
            flow.objects().any(|(id, state)| {
                id == *object
                    && state
                        .representation
                        .card_like()
                        .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                        == Some(definition)
            }) && game.current_characteristics(*object).unwrap().controller == Some(controller)
        })
        .expect("controller's printed Hatchling")
}

fn check_hatchling(
    game: &MagicEngine,
    controller: PlayerId,
    expected_counters: i64,
    devoured: bool,
) {
    let object = hatchling(game, controller);
    let flow = game.state().active_flow_context().unwrap();
    let state = flow.objects().find(|(id, _)| *id == object).unwrap().1;
    let counters = state.counters.get(&CounterKindId(1)).map_or(0, |n| n.get());
    assert_eq!(counters, expected_counters);
    let c = game.current_characteristics(object).unwrap();
    assert_eq!(
        (c.power.unwrap().get(), c.toughness.unwrap().get()),
        (2 + expected_counters, 2 + expected_counters)
    );
    for name in ["Flying", "Trample"] {
        let keyword = game
            .card_pack()
            .catalog()
            .registries
            .keywords
            .id_for(name)
            .unwrap();
        assert_eq!(
            c.keywords.contains(&keyword),
            devoured,
            "{name} depends on this Hatchling's devour"
        );
    }
}

/// Float precisely the fixture's lands via issued actions. Two mana remains
/// after Hatchling's cost, with at least one green, for the later control.
fn float_lands(game: &mut MagicEngine, id: &mut u64, oracle: &str, count: usize) {
    let definition = game.card_pack().id_for_oracle(oracle).unwrap();
    for _ in 0..count {
        let flow = game.state().active_flow_context().unwrap();
        let source = flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap()).unwrap()
            .iter().copied().find(|object| flow.objects().any(|(id, state)| {
                id == *object && state.representation.card_like()
                    .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition) == Some(definition)
                    && matches!(&state.role, ObjectRole::Permanent(permanent) if permanent.base_controller == A && !permanent.tapped)
            })).expect("named land available for payment");
        let command = MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source,
                ability_ordinal: 0,
                mana_kind: None,
                counters_removed: None,
                sacrifice: None,
            },
        };
        let mut projection = ViewerProjection::for_player_view(A, 7);
        let action = game
            .player_view_action_for_command(&mut projection, A, &command)
            .unwrap();
        let action = vizier_magic_wire::decode_recipient_action(
            &vizier_magic_wire::encode_recipient_action(&action),
        )
        .unwrap();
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
        assert_eq!(bound, command);
        assert!(matches!(
            game.submit(meta, bound),
            MagicOutcome::Committed(_)
        ));
        *id += 1;
    }
}

fn payment(game: &mut MagicEngine, id: &mut u64, out: MagicOutcome) {
    match out {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            views(game, "payment");
            let parent = game.pending_command_id().unwrap();
            assert!(matches!(
                issued_payment(game, &payment, parent),
                MagicOutcome::Committed(_)
            ));
            *id = parent.0 + 1;
        }
        other => panic!("payment: {other:?}"),
    }
}

fn cast_until_devour(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..20 {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.phase == PhaseKind::PrecombatMain {
            break;
        }
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    float_lands(game, id, MOUNTAIN, 2);
    float_lands(game, id, FOREST, 4);
    let card = object_in(game, Some(A), ZoneKind::Hand, HATCHLING);
    let out = issued(game, id, A, &MagicCommand::CastSpell { object: card });
    payment(game, id, out);
    views(game, "Hatchling spell on stack");
    for _ in 0..8 {
        if game.pending_object_group_decision().is_some() {
            return;
        }
        let out = pass(game, id);
        assert!(
            matches!(
                out,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
            ),
            "devour entry: {out:?}"
        );
    }
    panic!("devour entry choice not offered");
}

fn answer_devour(game: &mut MagicEngine, eat: bool) {
    let choice = game.pending_object_group_decision().expect("devour choice");
    assert_eq!(choice.player, A);
    assert_eq!((choice.minimum, choice.maximum), (0, 2));
    assert_eq!(choice.candidates.len(), 2);
    assert!(
        !choice.candidates.contains(&hatchling(game, B)),
        "opponent's creature is not offered"
    );
    let objects = if eat {
        vec![choice.candidates[0]]
    } else {
        Vec::new()
    };
    let command = MagicCommand::ChooseObjectGroup {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        objects,
    };
    let mut id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(game, &mut id, A, &command),
        MagicOutcome::Committed(_)
    ));
}

fn add_unrelated_counter(game: &mut MagicEngine, id: &mut u64) {
    let spell = object_in(game, Some(A), ZoneKind::Hand, PREPARATIONS);
    let out = issued(game, id, A, &MagicCommand::CastSpell { object: spell });
    assert!(
        matches!(out, MagicOutcome::Suspended(_)),
        "counter spell target: {out:?}"
    );
    views(game, "counter control target");
    let mut actor = root(game, A).expect("counter control authority root");
    let target = hatchling(&actor, A);
    let choice = actor
        .pending_target_decision()
        .expect("counter control target");
    let command = choice.choose_single(Target::Object(target)).unwrap();
    *id = actor.pending_command_id().unwrap().0;
    let out = issued(&mut actor, id, A, &command);
    payment(&mut actor, id, out);
    views(&actor, "counter control spell on stack");
    for _ in 0..2 {
        assert!(matches!(pass(&mut actor, id), MagicOutcome::Committed(_)));
    }
    *game = actor;
}

#[test]
fn printed_hellkite_devour_identity_and_unrelated_counters_survive_recipient_roots() {
    let game = fixture();
    views(&game, "initial");
    for viewer in [A, B] {
        let mut cast = root(&game, viewer).expect("initial independent recipient root");
        let mut id = 1000 + u64::from(viewer.0) * 100;
        cast_until_devour(&mut cast, &mut id);
        devour_views(&cast, "entry devour choice");
        for eat in [false, true] {
            let mut chooser = root(&cast, A).expect("devour chooser root");
            answer_devour(&mut chooser, eat);
            assert_eq!(
                region(&chooser, A, ZoneKind::Graveyard).len(),
                usize::from(eat)
            );
            check_hatchling(&chooser, A, if eat { 1 } else { 0 }, eat);
            check_hatchling(&chooser, B, 1, false);
            views(&chooser, "entry committed");
            for entry_viewer in [A, B] {
                let mut branch = root(&chooser, entry_viewer).expect("entered independent root");
                check_hatchling(&branch, A, if eat { 1 } else { 0 }, eat);
                check_hatchling(&branch, B, 1, false);
                if !eat {
                    let mut next = 3000 + u64::from(entry_viewer.0) * 100;
                    add_unrelated_counter(&mut branch, &mut next);
                    check_hatchling(&branch, A, 1, false);
                    check_hatchling(&branch, B, 1, false);
                }
                views(&branch, "after counter control");
                for observer in [A, B] {
                    let result = root(&branch, observer).expect("final independent recipient root");
                    check_hatchling(&result, A, 1, eat);
                    check_hatchling(&result, B, 1, false);
                }
            }
        }
    }
}

const HEXMAGE: &str = "fcb2a95b-cef0-4b29-8b2b-538f380aff2b";
const UNSUMMON: &str = "837182db-1bf3-4a2c-bd01-1af9d9873561";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

fn history_fixture() -> MagicEngine {
    let hexmage = include_str!("hexmage-sources.jsonl")
        .lines()
        .find(|line| line.contains(HEXMAGE))
        .unwrap();
    let source = format!(
        "{}\n{hexmage}\n",
        include_str!("hellkite_hatchling_sources.jsonl")
    );
    let pack = wire_pack(&source);
    let mut rows = vec![
        (HATCHLING, A, ZoneKind::Hand, 0),
        (HATCHLING, B, ZoneKind::Battlefield, 1),
        (HEXMAGE, B, ZoneKind::Battlefield, 0),
        (BEAR, A, ZoneKind::Battlefield, 0),
        (BEAR, A, ZoneKind::Battlefield, 0),
        (UNSUMMON, A, ZoneKind::Hand, 0),
    ];
    rows.extend(std::iter::repeat_n(
        (ISLAND, A, ZoneKind::Battlefield, 0),
        1,
    ));
    rows.extend(std::iter::repeat_n(
        (MOUNTAIN, A, ZoneKind::Battlefield, 0),
        2,
    ));
    rows.extend(std::iter::repeat_n(
        (FOREST, A, ZoneKind::Battlefield, 0),
        6,
    ));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (FOREST, player, ZoneKind::Library, 0),
            4,
        ));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone, plus_one_counters)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters,
            attached_to: None,
        })
        .collect();
    MagicEngine::new_puzzle(
        MatchId([165; 16]),
        [165; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

/// Pass priority using the current holder's issued recipient action.
fn history_pass(game: &mut MagicEngine, id: &mut u64) -> MagicOutcome {
    use vizier_magic_wire::state::PriorityState;
    let PriorityState::Window { holder, .. } =
        game.state().active_flow_context().unwrap().flow().priority
    else {
        panic!("priority")
    };
    let command = MagicCommand::PassPriority;
    let mut projection = ViewerProjection::for_player_view(holder, 7);
    let action = game
        .player_view_action_for_command(&mut projection, holder, &command)
        .expect("issued pass");
    let action = vizier_magic_wire::decode_recipient_action(
        &vizier_magic_wire::encode_recipient_action(&action),
    )
    .unwrap();
    let (meta, bound) = game
        .player_view_dispatch(
            &mut projection,
            &action,
            ActorId(100 + u64::from(holder.0)),
            ClientCommandId(*id),
        )
        .unwrap();
    assert_eq!(bound, command);
    let out = game.submit(meta, bound);
    if matches!(out, MagicOutcome::Committed(_)) {
        *id += 1;
    }
    out
}

fn history_cast_until_devour(game: &mut MagicEngine, id: &mut u64) {
    float_lands(game, id, MOUNTAIN, 1);
    float_lands(game, id, FOREST, 3);
    let card = object_in(game, Some(A), ZoneKind::Hand, HATCHLING);
    let out = issued(game, id, A, &MagicCommand::CastSpell { object: card });
    payment(game, id, out);
    views(game, "Hatchling spell on stack");
    for _ in 0..8 {
        if game.pending_object_group_decision().is_some() {
            return;
        }
        let out = history_pass(game, id);
        assert!(
            matches!(
                out,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
            ),
            "entry choice: {out:?}"
        );
    }
    panic!("entry choice was not offered");
}

/// Issue Hexmage's activation and target from its controller's recipient root.
fn remove_devour_counter(game: &mut MagicEngine, id: &mut u64) -> ObjectId {
    use vizier_magic_wire::state::PriorityState;
    let flow = game.state().active_flow_context().unwrap();
    let PriorityState::Window { holder, .. } = flow.flow().priority else {
        panic!("priority")
    };
    if holder == A {
        assert!(matches!(history_pass(game, id), MagicOutcome::Committed(_)));
    }
    let source = object_in(game, None, ZoneKind::Battlefield, HEXMAGE);
    let command = MagicCommand::ActivateAbility {
        activation: vizier_magic_wire::AbilityActivation {
            source,
            ability_ordinal: 1,
        },
    };
    let out = issued(game, id, B, &command);
    assert!(
        matches!(out, MagicOutcome::Suspended(_)),
        "target decision: {out:?}"
    );
    views(game, "counter removal target");
    let mut actor = root(game, B).expect("ability controller root");
    let target = hatchling(&actor, A);
    let choice = actor.pending_target_decision().expect("target decision");
    let command = choice
        .choose_single(Target::Object(target))
        .expect("legal target");
    *id = actor.pending_command_id().unwrap().0;
    let out = issued(&mut actor, id, B, &command);
    payment(&mut actor, id, out);
    object_in(&actor, Some(B), ZoneKind::Graveyard, HEXMAGE);
    check_hatchling(&actor, A, 1, true);
    views(&actor, "counter removal on stack");
    *game = actor;
    for _ in 0..2 {
        assert!(matches!(history_pass(game, id), MagicOutcome::Committed(_)));
    }
    assert_eq!(
        hatchling(game, A),
        target,
        "the permanent did not change zones"
    );
    check_hatchling(game, A, 0, true);
    target
}

/// Bounce the old permanent, then cast the same printed card from hand.
fn bounce_and_recast_without_devour(game: &mut MagicEngine, id: &mut u64) {
    use vizier_magic_wire::state::PriorityState;
    let flow = game.state().active_flow_context().unwrap();
    assert_eq!(flow.flow().turn.phase, PhaseKind::PrecombatMain);
    assert!(matches!(flow.flow().priority, PriorityState::Window { holder, .. } if holder == A));
    float_lands(game, id, ISLAND, 1);
    let spell = object_in(game, Some(A), ZoneKind::Hand, UNSUMMON);
    let out = issued(game, id, A, &MagicCommand::CastSpell { object: spell });
    assert!(
        matches!(out, MagicOutcome::Suspended(_)),
        "bounce target: {out:?}"
    );
    views(game, "bounce target");
    let mut actor = root(game, A).expect("bounce target authority root");
    let old = hatchling(&actor, A);
    let choice = actor
        .pending_target_decision()
        .expect("bounce target choice");
    let command = choice
        .choose_single(Target::Object(old))
        .expect("legal bounce target");
    *id = actor.pending_command_id().unwrap().0;
    let out = issued(&mut actor, id, A, &command);
    payment(&mut actor, id, out);
    views(&actor, "bounce spell on stack");
    for _ in 0..2 {
        assert!(matches!(
            history_pass(&mut actor, id),
            MagicOutcome::Committed(_)
        ));
    }
    let in_hand = object_in(&actor, Some(A), ZoneKind::Hand, HATCHLING);
    assert_ne!(in_hand, old, "bounce creates a new hand object");
    object_in(&actor, Some(A), ZoneKind::Graveyard, UNSUMMON);
    check_hatchling(&actor, B, 1, false);
    views(&actor, "Hatchling returned to hand");
    let flow = actor.state().active_flow_context().unwrap();
    assert_eq!(flow.flow().turn.phase, PhaseKind::PrecombatMain);
    assert!(matches!(flow.flow().priority, PriorityState::Window { holder, .. } if holder == A));
    // Both casts have exactly R and three G available; payment cannot consume
    // the Island or select the lands reserved for the second cast.
    float_lands(&mut actor, id, MOUNTAIN, 1);
    float_lands(&mut actor, id, FOREST, 3);
    let card = object_in(&actor, Some(A), ZoneKind::Hand, HATCHLING);
    let out = issued(&mut actor, id, A, &MagicCommand::CastSpell { object: card });
    payment(&mut actor, id, out);
    views(&actor, "recast Hatchling on stack");
    for _ in 0..8 {
        if actor.pending_object_group_decision().is_some() {
            break;
        }
        let out = history_pass(&mut actor, id);
        assert!(
            matches!(
                out,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
            ),
            "recast entry choice: {out:?}"
        );
    }
    let choice = actor
        .pending_object_group_decision()
        .expect("fresh entry choice");
    assert_eq!(choice.player, A);
    assert_eq!((choice.minimum, choice.maximum), (0, 1));
    assert_eq!(choice.candidates.len(), 1);
    assert!(!choice.candidates.contains(&hatchling(&actor, B)));
    devour_views(&actor, "recast entry decision");
    let mut chooser = root(&actor, A).expect("fresh entry authority root");
    let choice = chooser
        .pending_object_group_decision()
        .expect("restored fresh entry choice");
    let command = MagicCommand::ChooseObjectGroup {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        objects: Vec::new(),
    };
    *id = chooser.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(&mut chooser, id, A, &command),
        MagicOutcome::Committed(_)
    ));
    check_hatchling(&chooser, A, 0, false);
    *game = chooser;
}

#[test]
fn printed_hellkite_retains_devour_after_counter_removal_but_not_a_new_incarnation() {
    let initial = history_fixture();
    views(&initial, "history initial");
    for initial_viewer in [A, B] {
        let mut game = root(&initial, initial_viewer).expect("initial history recipient root");
        let mut id = 1000 + u64::from(initial_viewer.0) * 100;
        for _ in 0..20 {
            if game
                .state()
                .active_flow_context()
                .unwrap()
                .flow()
                .turn
                .phase
                == PhaseKind::PrecombatMain
            {
                break;
            }
            assert!(matches!(
                history_pass(&mut game, &mut id),
                MagicOutcome::Committed(_)
            ));
        }
        history_cast_until_devour(&mut game, &mut id);
        devour_views(&game, "first entry choice");
        let mut chooser = root(&game, A).expect("first entry chooser root");
        answer_devour(&mut chooser, true);
        check_hatchling(&chooser, A, 1, true);
        views(&chooser, "devour committed");
        for viewer in [A, B] {
            let mut removed = root(&chooser, viewer).expect("devoured recipient root");
            let mut next = 3000 + u64::from(viewer.0) * 100;
            remove_devour_counter(&mut removed, &mut next);
            views(&removed, "counter removed");
            for after_viewer in [A, B] {
                let mut returned =
                    root(&removed, after_viewer).expect("counter removal recipient root");
                check_hatchling(&returned, A, 0, true);
                check_hatchling(&returned, B, 1, false);
                let mut next = 5000 + u64::from(after_viewer.0) * 100;
                bounce_and_recast_without_devour(&mut returned, &mut next);
                views(&returned, "new incarnation");
                for final_viewer in [A, B] {
                    let final_root =
                        root(&returned, final_viewer).expect("new incarnation recipient root");
                    check_hatchling(&final_root, A, 0, false);
                    check_hatchling(&final_root, B, 1, false);
                }
            }
        }
    }
}
