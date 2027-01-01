//! The controller of a resolving cause is independent of the discarded card's owner.
use crate::common::{issued, issued_payment, pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, StackAbilityKind, TypedValue, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const PURGE: &str = "6af596d2-f075-4f55-b088-a5237fcdaa51";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const SKEINS: &str = "7397036f-8114-47cc-b52f-c532a6845d16";
const RAT: &str = "2f807301-37df-4724-871a-08e3512b07b3";
const ELVES: &str = "68954295-54e3-4303-a6bc-fc4547a4e3a3";

fn setup(spell: &str) -> (MagicEngine, u64) {
    use ZoneKind::{Battlefield, Hand, Library};
    let pack = wire_pack(include_str!("psychic_purge.jsonl"));
    let mut rows = vec![(spell, A, Hand)];
    if spell == PURGE {
        rows.extend([(ISLAND, A, Battlefield), (ELVES, B, Battlefield)]);
    } else {
        rows.push((PURGE, B, Hand));
        rows.extend(std::iter::repeat_n((SWAMP, A, Battlefield), 3));
        // Both players discard this card to the same spell. Only B's triggers.
        if spell == SKEINS {
            rows.push((PURGE, A, Hand));
        }
    }
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((ISLAND, player, Library), 4));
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
        MatchId([72; 16]),
        [72; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            return (game, id);
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
}

fn cast(game: &mut MagicEngine, id: &mut u64, spell: &str, target: Option<Target>) {
    let (land, amount) = if spell == PURGE {
        (ISLAND, 1)
    } else {
        (SWAMP, if spell == RAT { 2 } else { 3 })
    };
    tap_mana(game, id, A, land, amount);
    let object = object_in(game, Some(A), ZoneKind::Hand, spell);
    let mut result = issued(game, id, A, &MagicCommand::CastSpell { object });
    if let Some(target) = target {
        let MagicOutcome::Suspended(pending) = result else {
            panic!("expected any-target selection")
        };
        view_roundtrip_and_root(game, B, "psychic-purge", "target");
        *id = game.pending_command_id().unwrap().0;
        result = issued(game, id, A, &pending.choose_single(target).unwrap());
    }
    if let MagicOutcome::SuspendedPayment(pending) = result {
        let command = game.pending_command_id().unwrap();
        assert!(matches!(
            issued_payment(game, &pending, command),
            MagicOutcome::Committed(_)
        ));
        *id = command.0 + 1;
    } else {
        assert!(matches!(result, MagicOutcome::Committed(_)));
    }
}

fn totals(game: &MagicEngine, a: i64, b: i64, stack: usize) {
    let flow = game.state().active_flow_context().unwrap();
    assert_eq!(flow.instance().players[&A].life.get(), a);
    assert_eq!(flow.instance().players[&B].life.get(), b);
    let location = flow.location(ZoneKind::Stack, None).unwrap();
    assert_eq!(flow.objects_in(location).unwrap().len(), stack);
}

fn pending_loss(game: &MagicEngine) {
    totals(game, 20, 20, 1);
    object_in(game, Some(B), ZoneKind::Graveyard, PURGE);
    let flow = game.state().active_flow_context().unwrap();
    let location = flow.location(ZoneKind::Stack, None).unwrap();
    let id = flow.objects_in(location).unwrap()[0];
    let ObjectRole::StackAbility(trigger) = &flow.object(id).unwrap().role else {
        panic!("expected the discard trigger")
    };
    assert!(matches!(trigger.kind, StackAbilityKind::Triggered { .. }));
    assert_eq!(trigger.controller, B);
    assert_eq!(trigger.captured, [TypedValue::Player(A)]);
}

#[test]
fn forced_discard_retains_spell_or_ability_controller_in_both_roots() {
    for cause in [SKEINS, RAT] {
        let (mut game, mut id) = setup(cause);
        cast(&mut game, &mut id, cause, None);
        if cause == RAT {
            resolve(&mut game, &mut id);
            object_in(&game, None, ZoneKind::Battlefield, RAT);
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
        let mut outcome = pass(&mut game, &mut id);
        let players: &[PlayerId] = if cause == SKEINS { &[A, B] } else { &[B] };
        for &player in players {
            // The creature's trigger opens the choice after the pass
            // commits. The spell suspends during its joint discard.
            if cause == SKEINS {
                assert!(matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)));
            } else {
                assert!(matches!(outcome, MagicOutcome::Committed(_)));
            }
            let group = game
                .pending_object_group_decision()
                .expect("discard choice");
            assert_eq!(group.authority, player);
            let purge = object_in(&game, Some(player), ZoneKind::Hand, PURGE);
            let choice = group.choose(vec![purge]).unwrap();
            id = game.pending_command_id().unwrap().0;
            outcome = issued(&mut game, &mut id, player, &choice);
        }
        assert!(matches!(outcome, MagicOutcome::Committed(_)));
        if cause == SKEINS {
            object_in(&game, Some(A), ZoneKind::Graveyard, SKEINS);
            object_in(&game, Some(A), ZoneKind::Graveyard, PURGE);
        }
        pending_loss(&game);
        for viewer in [A, B] {
            let mut copy = root(&game, viewer).unwrap();
            pending_loss(&copy);
            let invalid = root_with_graph(&game, viewer, |graph| {
                let trigger = graph.stack[0].references.triggered.as_mut().unwrap();
                assert_eq!(trigger.owner, B);
                assert_eq!(trigger.controller, B);
                assert_eq!(
                    trigger.captures,
                    [vizier_magic_wire::SemanticTriggerCapture::Player(A)]
                );
                trigger.captures = vec![vizier_magic_wire::SemanticTriggerCapture::Player(B)];
            });
            assert!(invalid.is_err(), "discarder cannot be its own opponent");
            let mut next = 1000;
            resolve(&mut copy, &mut next);
            totals(&copy, 15, 20, 0);
        }
        resolve(&mut game, &mut id);
        totals(&game, 15, 20, 0);
    }
}

#[test]
fn cast_damages_player_or_creature_without_discard_trigger() {
    for creature in [false, true] {
        let (mut game, mut id) = setup(PURGE);
        let target = if creature {
            Target::Object(object_in(&game, None, ZoneKind::Battlefield, ELVES))
        } else {
            Target::Player(B)
        };
        cast(&mut game, &mut id, PURGE, Some(target));
        for viewer in [A, B] {
            let mut copy = root(&game, viewer).unwrap();
            let mut next = 1000;
            resolve(&mut copy, &mut next);
            totals(&copy, 20, if creature { 20 } else { 19 }, 0);
            object_in(&copy, Some(A), ZoneKind::Graveyard, PURGE);
            if creature {
                object_in(&copy, Some(B), ZoneKind::Graveyard, ELVES);
            }
        }
        resolve(&mut game, &mut id);
        totals(&game, 20, if creature { 20 } else { 19 }, 0);
    }
}
