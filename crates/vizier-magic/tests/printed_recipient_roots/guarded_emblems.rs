//! Rebuild each recipient's public emblem and continue play from that root.

use crate::common::{advance_quietly, issued, issued_payment, submit, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{MatchStatus, ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target,
};

const SOURCE: &str = include_str!("guarded_emblems.jsonl");
const SERRA: &str = "8b0e2382-dd91-42e6-aba3-5e8a15418a49";
const GIDEON: &str = "a9bbaad7-c016-4908-a6a7-2c26112a6bf6";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const THOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

fn main_phase(game: &mut MagicEngine, id: &mut u64, player: PlayerId) {
    for _ in 0..100 {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.normal_turn_player == player
            && turn.phase == PhaseKind::PrecombatMain
            && turn.step.is_none()
        {
            return;
        }
        assert!(matches!(
            advance_quietly(game, id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("no first main phase");
}

fn fixture(walker: &str, creatures: &[&str]) -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![(walker, A, ZoneKind::Hand), (MEMNITE, A, ZoneKind::Hand)];
    rows.extend(creatures.iter().map(|id| (*id, A, ZoneKind::Battlefield)));
    rows.extend(std::iter::repeat_n((PLAINS, A, ZoneKind::Battlefield), 4));
    rows.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Battlefield), 2));
    rows.extend(std::iter::repeat_n((BOLT, A, ZoneKind::Hand), 2));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 4));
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
            life: [2, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    main_phase(&mut game, &mut id, A);
    for player in [A, B] {
        root(&game, player).expect("initial recipient root");
    }
    tap_mana(
        &mut game,
        &mut id,
        A,
        PLAINS,
        if walker == SERRA { 4 } else { 3 },
    );
    cast(&mut game, &mut id, walker, None);
    (game, id)
}

fn announce(game: &mut MagicEngine, id: &mut u64, command: &MagicCommand, target: Option<Target>) {
    let mut outcome = issued(game, id, A, command);
    if let Some(target) = target {
        let MagicOutcome::Suspended(decision) = outcome else {
            panic!("expected target choice");
        };
        *id = game.pending_command_id().unwrap().0;
        outcome = issued(game, id, A, &decision.choose_single(target).unwrap());
    }
    if let MagicOutcome::SuspendedPayment(payment) = &outcome {
        let pending = game.pending_command_id().unwrap();
        outcome = issued_payment(game, payment, pending);
        *id = pending.0 + 1;
    }
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn cast(game: &mut MagicEngine, id: &mut u64, spell: &str, target: Option<Target>) {
    let object = object_in(game, Some(A), ZoneKind::Hand, spell);
    announce(game, id, &MagicCommand::CastSpell { object }, target);
    resolve(game, id);
}

fn bolt(game: &mut MagicEngine, id: &mut u64, target: Target) {
    tap_mana(game, id, A, MOUNTAIN, 1);
    cast(game, id, BOLT, Some(target));
}

fn activate(
    game: &mut MagicEngine,
    id: &mut u64,
    walker: &str,
    ordinal: u32,
    target: Option<Target>,
) {
    let source = object_in(game, None, ZoneKind::Battlefield, walker);
    let activation = AbilityActivation {
        source,
        ability_ordinal: ordinal,
    };
    announce(
        game,
        id,
        &MagicCommand::ActivateAbility { activation },
        target,
    );
}

fn life(game: &MagicEngine) -> i64 {
    game.state()
        .active_instance()
        .players
        .get(&A)
        .unwrap()
        .life
        .get()
}

fn count_emblems(game: &MagicEngine) -> usize {
    let context = game.state().active_flow_context().unwrap();
    context
        .objects_in(context.location(ZoneKind::Command, None).unwrap())
        .unwrap()
        .iter()
        .filter(|id| {
            matches!(
                context.object(**id).unwrap().role,
                ObjectRole::Emblem { controller: A }
            )
        })
        .count()
}

fn power(game: &MagicEngine, oracle: &str) -> i64 {
    let object = object_in(game, None, ZoneKind::Battlefield, oracle);
    game.current_characteristics(object)
        .unwrap()
        .power
        .unwrap()
        .get()
}

fn emblem(game: &mut MagicEngine, id: &mut u64, walker: &str) {
    activate(game, id, walker, 2, None);
    // At zero loyalty the source has already left. Both recipients still
    // have the stack ability and can finish creating the command-zone object.
    for viewer in [A, B] {
        let mut copy = root(game, viewer).expect("loyalty ability on the stack");
        resolve(&mut copy, &mut 100);
        assert_eq!(count_emblems(&copy), 1);
    }
    resolve(game, id);
    assert_eq!(count_emblems(game), 1);
}

#[test]
fn serra_floor_switches_on_after_the_creator_leaves() {
    let (mut game, mut id) = fixture(SERRA, &[]);
    activate(&mut game, &mut id, SERRA, 0, None);
    resolve(&mut game, &mut id);
    main_phase(&mut game, &mut id, B);
    main_phase(&mut game, &mut id, A);
    emblem(&mut game, &mut id, SERRA);
    for viewer in [A, B] {
        let mut absent = root(&game, viewer).unwrap();
        object_in(&absent, Some(A), ZoneKind::Graveyard, SERRA);
        bolt(&mut absent, &mut 100, Target::Player(A));
        assert!(matches!(absent.state().status(), MatchStatus::Ended { .. }));

        let mut copy = root(&game, viewer).unwrap();
        let mut id = 200;
        cast(&mut copy, &mut id, MEMNITE, None);
        bolt(&mut copy, &mut id, Target::Player(A));
        assert_eq!(life(&copy), 1);
        bolt(&mut copy, &mut id, Target::Player(A));
        assert_eq!(life(&copy), 1);
        assert!(matches!(copy.state().status(), MatchStatus::InProgress));
    }
}

#[test]
fn gideon_prohibits_loss_until_the_last_walker_leaves() {
    let (mut game, mut id) = fixture(GIDEON, &[]);
    emblem(&mut game, &mut id, GIDEON);
    bolt(&mut game, &mut id, Target::Player(A));
    assert_eq!(life(&game), -1);
    assert!(matches!(game.state().status(), MatchStatus::InProgress));
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).expect("negative life with a live emblem");
        assert_eq!(count_emblems(&copy), 1);
        assert_eq!(life(&copy), -1);
        let walker = object_in(&copy, None, ZoneKind::Battlefield, GIDEON);
        bolt(&mut copy, &mut 100, Target::Object(walker));
        assert!(matches!(copy.state().status(), MatchStatus::Ended { .. }));
    }
}

#[test]
fn serra_flying_bonus_and_angel_use_independent_activations() {
    let (game, _) = fixture(SERRA, &[THOPTER, BEAR]);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut id = 100;
        activate(&mut copy, &mut id, SERRA, 0, None);
        resolve(&mut copy, &mut id);
        assert_eq!(power(&copy, THOPTER), 1);
        assert_eq!(power(&copy, BEAR), 2);
        main_phase(&mut copy, &mut id, B);
        assert_eq!(power(&copy, THOPTER), 0);
        main_phase(&mut copy, &mut id, A);
        activate(&mut copy, &mut id, SERRA, 1, None);
        resolve(&mut copy, &mut id);
        let context = copy.state().active_flow_context().unwrap();
        let (angel, _) = context
            .objects()
            .find(|(_, state)| state.is_token())
            .unwrap();
        let values = copy.current_characteristics(angel).unwrap();
        assert_eq!(values.power.unwrap().get(), 4);
        assert_eq!(values.toughness.unwrap().get(), 4);
        for name in ["Flying", "Vigilance"] {
            let keyword = copy
                .card_pack()
                .catalog()
                .registries
                .keywords
                .id_for(name)
                .unwrap();
            assert!(values.keywords.contains(&keyword));
        }
    }
}

fn unblocked_attack(game: &mut MagicEngine, id: &mut u64) -> i64 {
    let attacker = object_in(game, None, ZoneKind::Battlefield, BEAR);
    // Pass through the first main phase and beginning of combat.
    resolve(game, id);
    resolve(game, id);
    let attack = MagicCommand::DeclareAttackers {
        attacker_defenders: vec![],
        attackers: vec![attacker],
        defender: B,
        bands: vec![],
    };
    assert!(matches!(
        issued(game, id, A, &attack),
        MagicOutcome::Committed(_)
    ));
    resolve(game, id);
    let block = MagicCommand::DeclareBlockers { blocks: vec![] };
    assert!(matches!(
        submit(game, id, B, block),
        MagicOutcome::Committed(_)
    ));
    resolve(game, id);
    game.state()
        .active_instance()
        .players
        .get(&B)
        .unwrap()
        .life
        .get()
}

#[test]
fn gideon_shields_are_bound_to_the_dealer_or_the_recipient() {
    let (game, _) = fixture(GIDEON, &[BEAR]);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let bear = object_in(&copy, None, ZoneKind::Battlefield, BEAR);
        let mut id = 100;
        activate(&mut copy, &mut id, GIDEON, 0, Some(Target::Object(bear)));
        resolve(&mut copy, &mut id);
        let mut attack = root(&copy, viewer).expect("dealer shield");
        let mut turn_id = 500;
        assert_eq!(unblocked_attack(&mut attack, &mut turn_id), 20);
        main_phase(&mut attack, &mut turn_id, B);
        main_phase(&mut attack, &mut turn_id, A);
        assert_eq!(unblocked_attack(&mut attack, &mut turn_id), 18);

        let mut shield = root(&copy, viewer).expect("dealer shield");
        let bear = object_in(&shield, None, ZoneKind::Battlefield, BEAR);
        bolt(&mut shield, &mut 200, Target::Object(bear));
        object_in(&shield, Some(A), ZoneKind::Graveyard, BEAR);

        let mut copy = root(&game, viewer).unwrap();
        let mut id = 300;
        activate(&mut copy, &mut id, GIDEON, 1, None);
        resolve(&mut copy, &mut id);
        let mut shield = root(&copy, viewer).expect("animated planeswalker and recipient shield");
        let walker = object_in(&shield, None, ZoneKind::Battlefield, GIDEON);
        assert_eq!(power(&shield, GIDEON), 4);
        let keyword = shield
            .card_pack()
            .catalog()
            .registries
            .keywords
            .id_for("Indestructible")
            .unwrap();
        let animated = shield.current_characteristics(walker).unwrap();
        assert!(animated.keywords.contains(&keyword));
        bolt(&mut shield, &mut 400, Target::Object(walker));
        assert_eq!(power(&shield, GIDEON), 4);
    }
}
