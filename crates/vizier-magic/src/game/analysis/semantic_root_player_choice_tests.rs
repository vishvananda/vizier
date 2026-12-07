//! Player-choice purposes and target authority survive independent reconstruction.
use super::{choice_futures::every_answer, projected_view, truth};
use crate::game::in_flight::{InFlightAction, InFlightSubject};
use crate::game::semantic_setup::SemanticSetup;
use crate::game::test_support::{Driver, supported_playtest_pack};
use crate::state::{
    DamageState, MagicEventKind, ObjectRole, PermanentState, PlayerTopology, RegionPlacement,
    SeatId, Timestamp, TopologyDescriptor, ZoneChangeRequest, ZoneKind,
};
use crate::{
    MagicCommand, MagicEngine, MagicOutcome, SemanticReferenceTarget,
    SemanticTargetChoicePurpose as Purpose,
};
use vizier_core::{MatchId, ObjectId, PlayerId};

const PLAYERS: [PlayerId; 3] = [PlayerId(1), PlayerId(2), PlayerId(3)];

fn scene(twin: bool, sacrifice: bool) -> MagicEngine {
    let pack = supported_playtest_pack();
    let mut topology = TopologyDescriptor::standard_two_player([PLAYERS[0], PLAYERS[1]], 20.into());
    topology.players = PLAYERS
        .iter()
        .enumerate()
        .map(|(index, player)| PlayerTopology {
            player: *player,
            seat: SeatId(u32::try_from(index).unwrap()),
            starting_life: 20.into(),
        })
        .collect();
    let decks = PLAYERS
        .iter()
        .map(|player| {
            let hidden = if twin && *player != PLAYERS[0] {
                "Island"
            } else {
                "Forest"
            };
            let mut cards = vec![pack.id_for_name(hidden).unwrap(); 8];
            cards.extend(
                [
                    "Preacher",
                    "Demonic Hordes",
                    "Grizzly Bears",
                    "Llanowar Elves",
                    "Icy Manipulator",
                    "Swamp",
                    "Forest",
                    "Island",
                ]
                .into_iter()
                .map(|name| pack.id_for_name(name).unwrap()),
            );
            (*player, cards)
        })
        .collect();
    let engine =
        MagicEngine::new_with_topology(MatchId([255; 16]), [255; 32], pack, &topology, decks, 0)
            .unwrap();
    let mut setup = SemanticSetup::new(engine).unwrap();
    place(
        &mut setup,
        if sacrifice {
            "Demonic Hordes"
        } else {
            "Preacher"
        },
        PLAYERS[0],
        ZoneKind::Battlefield,
    );
    place(
        &mut setup,
        "Icy Manipulator",
        PLAYERS[0],
        ZoneKind::Battlefield,
    );
    for player in PLAYERS {
        place(&mut setup, "Grizzly Bears", player, ZoneKind::Battlefield);
        place(&mut setup, "Llanowar Elves", player, ZoneKind::Battlefield);
        place(
            &mut setup,
            if twin && player != PLAYERS[0] {
                "Island"
            } else {
                "Forest"
            },
            player,
            ZoneKind::Hand,
        );
    }
    if sacrifice {
        place(&mut setup, "Forest", PLAYERS[0], ZoneKind::Battlefield);
        place(&mut setup, "Swamp", PLAYERS[0], ZoneKind::Battlefield);
    }
    setup.finish().unwrap()
}

fn place(setup: &mut SemanticSetup, name: &str, player: PlayerId, zone: ZoneKind) {
    let engine = setup.engine();
    let definition = engine.pack.id_for_name(name).unwrap();
    let object = engine
        .objects_in(engine.location(ZoneKind::Library, Some(player)))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(definition))
        .unwrap();
    let timestamp = engine.state.next_timestamp;
    let role = if zone == ZoneKind::Battlefield {
        ObjectRole::Permanent(PermanentState {
            base_controller: player,
            controlled_since: Timestamp(0),
            tapped: false,
            tap_state_epoch: timestamp,
            phased_out: false,
            damage: DamageState {
                marked: 0.into(),
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
            battlefield_timestamp: timestamp,
            last_declared_attacker_turn: None,
        })
    } else {
        ObjectRole::ZoneCard
    };
    let request = ZoneChangeRequest::move_to(
        object,
        engine.state.active_game_id(),
        engine.location(zone, (zone != ZoneKind::Battlefield).then_some(player)),
        RegionPlacement::Top,
        role,
    );
    let batch = engine.zone_batch(&[request]).unwrap();
    setup
        .stage(vec![MagicEventKind::ZoneChanged(batch)])
        .unwrap();
}

fn object(engine: &MagicEngine, name: &str, owner: PlayerId) -> ObjectId {
    let definition = engine.pack.id_for_name(name).unwrap();
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| {
            engine.card_definition(*object) == Some(definition)
                && engine.owner(*object) == Some(owner)
        })
        .unwrap()
}

fn pending(twin: bool, sacrifice: bool) -> MagicEngine {
    let mut engine = scene(twin, sacrifice);
    let mut driver = Driver::new();
    if sacrifice {
        for _ in PLAYERS {
            driver.finish_turn(&mut engine);
        }
        for _ in PLAYERS {
            driver.pass_holder(&mut engine);
        }
        let payment = engine.pending_payment().expect("Hordes upkeep payment");
        let outcome = driver.submit(
            &mut engine,
            payment.player,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: crate::ManaPaymentChoice::Cancel,
            },
            String::new(),
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        assert!(engine.pending_target_decision().is_some());
    } else {
        let source = object(&engine, "Preacher", PLAYERS[0]);
        let outcome = driver.submit(
            &mut engine,
            PLAYERS[0],
            MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source,
                    ability_ordinal: 1,
                },
            },
            String::new(),
        );
        assert!(matches!(outcome, MagicOutcome::Suspended(_)), "{outcome:?}");
    }
    engine.validate_in_flight().unwrap();
    engine
}

#[test]
fn player_choice_roots_preserve_both_choosers_and_every_target_future() {
    let engine = pending(false, false);
    assert_eq!(
        projected_view(&engine, PLAYERS[0])
            .recipient()
            .graph()
            .pending_targets
            .as_ref()
            .unwrap()
            .purpose,
        Purpose::TargetChooser
    );
    for targets in every_answer(&engine, PLAYERS[0], 2) {
        let chooser = targets.in_flight.as_ref().unwrap().decision_player;
        assert_ne!(chooser, PLAYERS[0]);
        let view = projected_view(&targets, chooser);
        assert_eq!(
            view.recipient()
                .graph()
                .pending_targets
                .as_ref()
                .unwrap()
                .purpose,
            Purpose::Targets
        );
        for mut chosen in every_answer(&targets, chooser, 2) {
            let mut driver = Driver::new();
            driver.next_command = targets.in_flight.as_ref().unwrap().meta.command_id.0 + 1;
            for _ in PLAYERS {
                driver.pass_holder(&mut chosen);
            }
            driver.checkpoint(&chosen);
            assert!(
                chosen
                    .objects_in(chosen.location(ZoneKind::Battlefield, None))
                    .iter()
                    .any(|object| {
                        chosen.owner(*object) == Some(chooser)
                            && chosen.controller(*object) == Some(PLAYERS[0])
                    })
            );
        }
    }
}

#[test]
fn resolution_player_choices_rebuild_without_repeating_upkeep_prefixes() {
    let engine = pending(false, true);
    assert_eq!(
        projected_view(&engine, PLAYERS[0])
            .recipient()
            .graph()
            .pending_targets
            .as_ref()
            .unwrap()
            .purpose,
        Purpose::ResolutionOpponent
    );
    for objects in every_answer(&engine, PLAYERS[0], 2) {
        let chooser = objects.in_flight.as_ref().unwrap().decision_player;
        assert_ne!(chooser, PLAYERS[0]);
        for chosen in every_answer(&objects, chooser, 2) {
            assert_eq!(
                chosen
                    .objects_in(chosen.location(ZoneKind::Graveyard, Some(PLAYERS[0])))
                    .len(),
                1
            );
            assert!(chosen.in_flight.is_none());
        }
    }
}

#[test]
fn player_choice_graphs_hide_private_cards_and_reject_forged_purposes() {
    let engine = pending(false, false);
    let twin = pending(true, false);
    assert_eq!(
        projected_view(&engine, PLAYERS[0]),
        projected_view(&twin, PLAYERS[0])
    );
    let graph = projected_view(&engine, PLAYERS[0])
        .recipient()
        .graph()
        .clone();
    assert!(graph.visible_other_hands.is_empty());
    for player in &PLAYERS[1..] {
        let view = projected_view(&engine, *player);
        assert!(view.recipient().graph().pending_targets.is_none());
    }
    for mutation in 0..9 {
        let mut forged = graph.clone();
        let choice = forged.pending_targets.as_mut().unwrap();
        match mutation {
            0 => choice.purpose = Purpose::Targets,
            1 => choice.purpose = Purpose::ResolutionOpponent,
            2 => choice.purpose = Purpose::ResolutionNumber,
            3 => {
                choice.groups[0].legal_targets.pop();
            }
            4 => choice.groups[0].legal_targets[0] = SemanticReferenceTarget::Player(PLAYERS[0]),
            5 => choice.groups[0].maximum = 2,
            6 => choice.groups[0].division_total = Some(1),
            7 => choice.decision_player = PLAYERS[1],
            8 => choice.command_player = PLAYERS[1],
            _ => unreachable!(),
        }
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([254; 16]),
                [254; 32],
                engine.pack.clone(),
                &forged,
                &truth(&engine, &forged)
            )
            .is_err(),
            "accepted mutation {mutation}"
        );
    }
}

#[test]
fn target_chooser_purpose_requires_an_opponent_chosen_rule() {
    let mut engine = scene(false, false);
    let source = object(&engine, "Icy Manipulator", PLAYERS[0]);
    let driver = Driver::new();
    let cursor = InFlightAction::for_target_opponent_choice(
        &engine.state,
        driver.meta(&engine, PLAYERS[0]),
        InFlightSubject::ActivatedAbility(crate::AbilityActivation {
            source,
            ability_ordinal: 0,
        }),
        PLAYERS[0],
        PLAYERS[1..].to_vec(),
        crate::state::StackChoices::default(),
    )
    .unwrap();
    engine.in_flight = Some(cursor);
    assert!(engine.validate_in_flight().is_err());
    assert!(engine.semantic_reference_graph(PLAYERS[0]).is_err());
}
