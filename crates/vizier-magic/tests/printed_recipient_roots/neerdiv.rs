//! Printed controller, origin, and last-known information at recipient boundaries.
use super::common::{
    issued, issued_payment, pass, region, submit, view_roundtrip_and_root, wire_pack,
};
use super::knight::{object_in, root};
use vizier_content_magic::{
    AbilityZone, CounterKind, TriggerActivationKindFilter, TriggerControllerScope,
};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{
    ObjectReference, ObjectRole, PhaseKind, StackAbilityKind, ZoneKind,
};
use vizier_magic_wire::{
    AbilityActivation, CommandRejection, MagicCommand, MagicEngine, MagicOutcome,
    ManaAbilityActivation, PuzzleCard, PuzzleSetup, Target, TargetSelection, counter_kind_id,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const DIVER: &str = "b015ec84-95b9-4010-afef-d9d0cacb98dd";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const HEAD: &str = "4b6966f6-052f-4d1d-a3bf-1d3cc91c71d4";
const THINK: &str = "fa85c5a2-8e83-4624-a35a-a0bbf17ecbb4";
const ICY: &str = "3608f1f7-8dc5-4dd1-ae91-c830e1de9529";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const GUIDE: &str = "44e0ffa3-8915-4c1f-8f1a-4aeea1365f07";
const SKELETON: &str = "9dbc3530-b278-4c8d-b2cc-a09dfac9d5e5";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

fn fixture(extra: &[(&str, PlayerId, ZoneKind)]) -> MagicEngine {
    let pack = wire_pack(include_str!("neerdiv.jsonl"));
    let mut rows = vec![(DIVER, A, ZoneKind::Battlefield)];
    rows.extend_from_slice(extra);
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 6));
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
        MatchId([86; 16]),
        [86; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            return game;
        }
        assert!(id < 20);
        committed(&pass(&mut game, &mut id));
    }
}

fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn resolve(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..2 {
        committed(&pass(game, id));
    }
}

fn stack_size(game: &MagicEngine) -> usize {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Stack, None).unwrap())
        .unwrap()
        .len()
}

fn counters(game: &MagicEngine, oracle: &str) -> i64 {
    let object = object_in(game, None, ZoneKind::Battlefield, oracle);
    let row = game.state().active_object(object).unwrap();
    row.counters
        .get(&counter_kind_id(CounterKind::PlusOnePlusOne))
        .map_or(0, |amount| amount.get())
}

fn both(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, DIVER, stage);
    }
}

// The other seat can only see a wait. Resume with the acting seat's own
// bindings and the transaction ID recovered from its serialized graph.
fn resume(game: &mut MagicEngine, player: PlayerId, stage: &str) {
    let other = if player == A { B } else { A };
    view_roundtrip_and_root(game, other, DIVER, stage);
    *game = root(game, player).expect("chooser root");
}

fn paid(game: &mut MagicEngine, id: &mut u64, outcome: &MagicOutcome) {
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        resume(game, payment.player, "pay");
        let pending = game.pending_payment().unwrap();
        let command = game.pending_command_id().unwrap();
        committed(&issued_payment(game, &pending, command));
        *id = command.0 + 1;
    } else {
        committed(outcome);
    }
}

fn activate(source: ObjectId) -> MagicCommand {
    MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: 0,
        },
    }
}

fn target_permanent(game: &mut MagicEngine, id: &mut u64, source: ObjectId, oracle: &str) {
    assert!(matches!(
        issued(game, id, A, &activate(source)),
        MagicOutcome::Suspended(_)
    ));
    resume(game, A, "activate");
    let pending = game.pending_target_decision().unwrap();
    assert!(pending.choose_single(Target::Player(B)).is_none());
    let object = object_in(game, None, ZoneKind::Battlefield, oracle);
    let action = pending.choose_single(Target::Object(object)).unwrap();
    *id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, id, A, &action);
    paid(game, id, &outcome);
}

#[test]
fn printed_catalog_separates_spell_and_activation_origins() {
    let pack = wire_pack(include_str!("neerdiv.jsonl"));
    let id = pack.id_for_oracle(DIVER).unwrap();
    assert_eq!(pack.permanent_tapped_trigger_definitions(id).count(), 1);
    let mut spells = pack.spell_cast_trigger_definitions(id);
    let cast = spells.next().unwrap().trigger.as_ref().unwrap();
    assert!(spells.next().is_none());
    assert_eq!(
        cast.controller_scope,
        TriggerControllerScope::SourceController
    );
    let mut activations = pack.ability_activation_trigger_definitions(id);
    let observed = activations.next().unwrap().trigger.as_ref().unwrap();
    assert!(activations.next().is_none());
    assert!(observed.observes_graveyard_activation());
    assert_eq!(observed.controller_scope, cast.controller_scope);
    assert_eq!(
        observed.activation_kind_filter,
        TriggerActivationKindFilter::Any
    );
    let mut invalid = observed.clone();
    invalid.from_zone = Some(AbilityZone::Hand);
    assert!(!invalid.observes_graveyard_activation());
    invalid.from_zone = observed.from_zone;
    invalid.observation_condition = None;
    assert!(!invalid.observes_graveyard_activation());
}

#[test]
fn scavenge_uses_the_former_card_and_only_the_observer_draws() {
    let live = fixture(&[
        (HEAD, A, ZoneKind::Graveyard),
        (BEAR, B, ZoneKind::Battlefield),
    ]);
    for viewer in [A, B] {
        let mut game = root(&live, viewer).unwrap();
        let mut id = 100;
        let hand = region(&game, A, ZoneKind::Hand).len();
        let other = region(&game, B, ZoneKind::Hand).len();
        let source = object_in(&game, Some(A), ZoneKind::Graveyard, HEAD);
        target_permanent(&mut game, &mut id, source, BEAR);
        assert!(region(&game, A, ZoneKind::Graveyard).is_empty());
        let _ = object_in(&game, None, ZoneKind::Exile, HEAD);
        assert_eq!(stack_size(&game), 2);
        assert_eq!(counters(&game, DIVER), 0);
        for recipient in [A, B] {
            let mut copy = root(&game, recipient).unwrap();
            let mut next = 200;
            assert!(copy.state().active_objects().any(|(_, object)| {
                matches!(&object.role, ObjectRole::StackAbility(ability)
                    if ability.kind == StackAbilityKind::Activated
                        && matches!(ability.source, ObjectReference::LastKnown(_)))
            }));
            resolve(&mut copy, &mut next);
            assert_eq!(stack_size(&copy), 1);
            assert_eq!(region(&copy, A, ZoneKind::Hand).len(), hand + 1);
            assert_eq!(region(&copy, B, ZoneKind::Hand).len(), other);
            assert_eq!(counters(&copy, DIVER), 1);
            assert_eq!(counters(&copy, BEAR), 0);
            both(&copy, "after draw");
            resolve(&mut copy, &mut next);
            assert_eq!(counters(&copy, BEAR), 1);
            assert_eq!(stack_size(&copy), 0);
            both(&copy, "after scavenge");
        }
    }
}

#[test]
fn cast_origin_is_independent_of_mana_activations_and_cast_from_hand() {
    for zone in [ZoneKind::Hand, ZoneKind::Graveyard] {
        let live = fixture(&[
            (THINK, A, zone),
            (ISLAND, A, ZoneKind::Battlefield),
            (ISLAND, A, ZoneKind::Battlefield),
            (ISLAND, A, ZoneKind::Battlefield),
        ]);
        for viewer in [A, B] {
            let mut game = root(&live, viewer).unwrap();
            let mut id = 100;
            let library = region(&game, A, ZoneKind::Library).len();
            let object = object_in(&game, Some(A), zone, THINK);
            let outcome = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
            assert!(matches!(outcome, MagicOutcome::SuspendedPayment(_)));
            paid(&mut game, &mut id, &outcome);
            let flashback = zone == ZoneKind::Graveyard;
            assert_eq!(stack_size(&game), if flashback { 2 } else { 1 });
            both(&game, "cast");
            if flashback {
                resolve(&mut game, &mut id);
                assert_eq!(region(&game, A, ZoneKind::Library).len(), library - 1);
                assert_eq!(stack_size(&game), 1);
                both(&game, "cast trigger resolved");
            }
            resolve(&mut game, &mut id);
            assert_eq!(stack_size(&game), 0);
            assert_eq!(counters(&game, DIVER), i64::from(flashback));
            assert_eq!(
                region(&game, A, ZoneKind::Library).len(),
                library - 1 - usize::from(flashback)
            );
            if flashback {
                let _ = object_in(&game, None, ZoneKind::Exile, THINK);
            } else {
                let _ = object_in(&game, Some(A), ZoneKind::Graveyard, THINK);
            }
            both(&game, "spell resolved");
        }
    }
}

#[test]
fn opposing_graveyard_activation_and_hand_mana_are_not_own_graveyard_events() {
    let live = fixture(&[
        (SKELETON, B, ZoneKind::Graveyard),
        (SWAMP, B, ZoneKind::Battlefield),
        (SWAMP, B, ZoneKind::Battlefield),
        (GUIDE, A, ZoneKind::Hand),
    ]);
    for viewer in [A, B] {
        let mut game = root(&live, viewer).unwrap();
        let mut id = 100;
        let source = object_in(&game, Some(A), ZoneKind::Hand, GUIDE);
        let mana = MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source,
                ability_ordinal: 0,
                mana_kind: None,
                counters_removed: None,
                sacrifice: None,
            },
        };
        committed(&issued(&mut game, &mut id, A, &mana));
        assert_eq!(stack_size(&game), 0);
        let _ = object_in(&game, None, ZoneKind::Exile, GUIDE);
        both(&game, "mana from hand");
        committed(&pass(&mut game, &mut id));
        let source = object_in(&game, Some(B), ZoneKind::Graveyard, SKELETON);
        let outcome = issued(&mut game, &mut id, B, &activate(source));
        paid(&mut game, &mut id, &outcome);
        assert_eq!(stack_size(&game), 1);
        both(&game, "opposing activation");
        resolve(&mut game, &mut id);
        let _ = object_in(&game, None, ZoneKind::Battlefield, SKELETON);
        assert_eq!(counters(&game, DIVER), 0);
        both(&game, "returned card");
    }
}

#[test]
fn tapping_offers_players_and_mills_current_power() {
    let live = fixture(&[
        (ICY, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Battlefield),
    ]);
    for viewer in [A, B] {
        let mut game = root(&live, viewer).unwrap();
        let mut id = 100;
        let source = object_in(&game, None, ZoneKind::Battlefield, ICY);
        target_permanent(&mut game, &mut id, source, DIVER);
        assert_eq!(stack_size(&game), 1);
        both(&game, "tap ability");
        resolve(&mut game, &mut id);
        resume(&mut game, A, "mill target");
        let pending = game.pending_target_decision().unwrap();
        let diver = object_in(&game, None, ZoneKind::Battlefield, DIVER);
        assert!(pending.choose_single(Target::Object(diver)).is_none());
        let invalid = MagicCommand::ChooseTargets {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            groups: vec![TargetSelection {
                group_id: pending.groups[0].id,
                targets: vec![Target::Object(diver)],
                divisions: Vec::new(),
            }],
        };
        let mut rejected = game.clone();
        let mut rejected_id = rejected.pending_command_id().unwrap().0;
        assert!(matches!(
            submit(&mut rejected, &mut rejected_id, A, invalid),
            MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
        ));
        assert_eq!(game.state(), rejected.state());
        assert!(pending.choose_single(Target::Player(A)).is_some());
        let command = pending.choose_single(Target::Player(B)).unwrap();
        id = game.pending_command_id().unwrap().0;
        committed(&issued(&mut game, &mut id, A, &command));
        for recipient in [A, B] {
            let mut copy = root(&game, recipient).unwrap();
            let mut next = 200;
            resolve(&mut copy, &mut next);
            assert_eq!(region(&copy, B, ZoneKind::Graveyard).len(), 2);
            assert!(region(&copy, A, ZoneKind::Graveyard).is_empty());
            assert_eq!(counters(&copy, DIVER), 0);
            both(&copy, "mill complete");
        }
    }
}

#[test]
fn departed_source_mills_with_its_last_counter_and_power() {
    let live = fixture(&[
        (HEAD, A, ZoneKind::Graveyard),
        (BEAR, B, ZoneKind::Battlefield),
        (ICY, A, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (BOLT, A, ZoneKind::Hand),
    ]);
    for viewer in [A, B] {
        let mut game = root(&live, viewer).unwrap();
        let mut id = 100;
        let source = object_in(&game, Some(A), ZoneKind::Graveyard, HEAD);
        target_permanent(&mut game, &mut id, source, BEAR);
        resolve(&mut game, &mut id);
        resolve(&mut game, &mut id);
        assert_eq!(counters(&game, DIVER), 1);
        let source = object_in(&game, None, ZoneKind::Battlefield, ICY);
        target_permanent(&mut game, &mut id, source, DIVER);
        resolve(&mut game, &mut id);
        resume(&mut game, A, "mill target");
        let command = game
            .pending_target_decision()
            .unwrap()
            .choose_single(Target::Player(B))
            .unwrap();
        id = game.pending_command_id().unwrap().0;
        committed(&issued(&mut game, &mut id, A, &command));

        let object = object_in(&game, Some(A), ZoneKind::Hand, BOLT);
        assert!(matches!(
            issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object }),
            MagicOutcome::Suspended(_)
        ));
        resume(&mut game, A, "removal target");
        let diver = object_in(&game, None, ZoneKind::Battlefield, DIVER);
        let action = game
            .pending_target_decision()
            .unwrap()
            .choose_single(Target::Object(diver))
            .unwrap();
        id = game.pending_command_id().unwrap().0;
        let outcome = issued(&mut game, &mut id, A, &action);
        paid(&mut game, &mut id, &outcome);
        resolve(&mut game, &mut id);
        let _ = object_in(&game, Some(A), ZoneKind::Graveyard, DIVER);
        assert_eq!(stack_size(&game), 1);
        for recipient in [A, B] {
            let mut copy = root(&game, recipient).unwrap();
            let mut next = 200;
            resolve(&mut copy, &mut next);
            assert_eq!(region(&copy, B, ZoneKind::Graveyard).len(), 3);
            assert_eq!(stack_size(&copy), 0);
            both(&copy, "mill after removal");
        }
    }
}
