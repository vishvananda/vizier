//! The two resolutions of a casualty spell read the recipient's history separately.
use crate::common::{issued, issued_payment, issued_payment_with_picks, pass, wire_pack};
use crate::knight::{object_in, resolve, root};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{
    Happening, HistoryFactKind, ModeId, ObjectReference, ObjectRole, PhaseKind, ZoneKind,
};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SIGIL: &str = "b9d9d118-a073-4e73-90fe-026462d1d895";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const THOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

fn fixture() -> MagicEngine {
    let pack = wire_pack(include_str!("grisly_sigil.jsonl"));
    let cards = [
        (SIGIL, A, ZoneKind::Hand),
        (SHOCK, A, ZoneKind::Hand),
        (SWAMP, A, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (MEMNITE, A, ZoneKind::Battlefield),
        (THOPTER, A, ZoneKind::Battlefield),
        (CRAB, B, ZoneKind::Battlefield),
        (SWAMP, A, ZoneKind::Library),
        (MOUNTAIN, B, ZoneKind::Library),
    ]
    .into_iter()
    .map(|(card, owner, zone)| PuzzleCard {
        definition: pack.id_for_oracle(card).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([94; 16]),
        [94; 32],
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
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    game
}

fn permanent(game: &MagicEngine, oracle: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, oracle)
}

fn check(game: &MagicEngine, damage: i64, life: i64) {
    let crab = permanent(game, CRAB);
    let flow = game.state().active_flow_context().unwrap();
    let ObjectRole::Permanent(row) = &flow.object(crab).unwrap().role else {
        panic!("missing permanent");
    };
    assert_eq!(row.damage.marked.get(), damage);
    assert_eq!(flow.instance().players[&A].life.get(), life);
    assert_eq!(flow.instance().players[&B].life.get(), 20);
    // A second hit adds another damage event but keeps just one turn fact.
    let records = flow
        .instance()
        .rules_history
        .facts
        .iter()
        .filter(|fact| {
            matches!(&fact.kind, HistoryFactKind::Happened {
            object: ObjectReference::Live(object),
            happening: Happening::NoncombatDamaged,
        } if *object == crab)
        })
        .count();
    assert_eq!(records, usize::from(damage > 0));
}

fn check_roots(game: &MagicEngine, damage: i64, life: i64) {
    check(game, damage, life);
    for viewer in [A, B] {
        check(
            &root(game, viewer).expect("independent recipient"),
            damage,
            life,
        );
    }
}

// Private announcement choices belong to A. B can only see the wait.
fn private_choice(game: &MagicEngine) -> MagicEngine {
    match root(game, B) {
        Ok(observer) => {
            assert!(
                observer
                    .pending_mode_decision()
                    .is_none_or(|offer| offer.authority != B)
            );
            assert!(
                observer
                    .pending_target_decision()
                    .is_none_or(|offer| offer.authority != B)
            );
            assert!(
                observer
                    .pending_payment()
                    .is_none_or(|offer| offer.authority != B)
            );
        }
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("observer projection failed: {error:?}"),
    }
    root(game, A).expect("acting recipient resumes its own choice")
}

fn cast_sigil(mut game: MagicEngine, casualty: bool) -> MagicEngine {
    let object = object_in(&game, Some(A), ZoneKind::Hand, SIGIL);
    let mut id = 300;
    let cast = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    assert!(matches!(cast, MagicOutcome::SuspendedModes(_)));
    let mut game = private_choice(&game);
    let modes = game.pending_mode_decision().unwrap();
    assert_eq!(modes.modes, [ModeId(1), ModeId(2)]);
    let mode = modes
        .choose_one(ModeId(if casualty { 2 } else { 1 }))
        .unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(&mut game, &mut id, A, &mode),
        MagicOutcome::Suspended(_)
    ));
    let mut game = private_choice(&game);
    let targets = game.pending_target_decision().unwrap();
    assert!(targets.choose_single(Target::Player(B)).is_none());
    assert!(
        targets
            .choose_single(Target::Object(permanent(&game, SWAMP)))
            .is_none()
    );
    let target = targets
        .choose_single(Target::Object(permanent(&game, CRAB)))
        .unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(&mut game, &mut id, A, &target),
        MagicOutcome::SuspendedPayment(_)
    ));
    let mut game = private_choice(&game);
    let payment = game.pending_payment().unwrap();
    let id = game.pending_command_id().unwrap();
    let outcome = if casualty {
        let paid = permanent(&game, MEMNITE);
        assert_eq!(payment.sacrifices, [paid]);
        issued_payment_with_picks(&mut game, &payment, id, &[paid])
    } else {
        assert!(payment.sacrifices.is_empty());
        issued_payment(&mut game, &payment, id)
    };
    assert!(matches!(outcome, MagicOutcome::Committed(_)));
    game
}

#[test]
fn both_recipients_resume_sigil_after_prior_noncombat_damage() {
    let mut game = fixture();
    check_roots(&game, 0, 20);
    let mut id = 100;
    let spell = object_in(&game, Some(A), ZoneKind::Hand, SHOCK);
    let cast = issued(
        &mut game,
        &mut id,
        A,
        &MagicCommand::CastSpell { object: spell },
    );
    let MagicOutcome::Suspended(targets) = cast else {
        panic!("Shock target")
    };
    let command = targets
        .choose_single(Target::Object(permanent(&game, CRAB)))
        .unwrap();
    let MagicOutcome::SuspendedPayment(payment) = issued(&mut game, &mut id, A, &command) else {
        panic!("Shock payment")
    };
    let pending = game.pending_command_id().unwrap();
    assert!(matches!(
        issued_payment(&mut game, &payment, pending),
        MagicOutcome::Committed(_)
    ));
    id = pending.0 + 1;
    resolve(&mut game, &mut id);
    check(&game, 2, 20);
    for viewer in [A, B] {
        let game = root(&game, viewer).unwrap();
        check(&game, 2, 20);
        let mut cast = cast_sigil(game, false);
        check_roots(&cast, 2, 20);
        let mut id = 400;
        resolve(&mut cast, &mut id);
        check_roots(&cast, 5, 23);
    }
}

#[test]
fn both_recipients_resolve_the_original_after_the_casualty_copy() {
    let mut game = cast_sigil(fixture(), true);
    check_roots(&game, 0, 20);
    object_in(&game, Some(A), ZoneKind::Graveyard, MEMNITE);
    let mut id = 500;
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    let prompt = pass(&mut game, &mut id);
    assert!(matches!(
        prompt,
        MagicOutcome::Suspended(_) | MagicOutcome::Committed(_)
    ));
    let choice = game.pending_target_decision().expect("copy target");
    let command = choice
        .choose_single(Target::Object(permanent(&game, CRAB)))
        .unwrap();
    id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(&mut game, &mut id, A, &command),
        MagicOutcome::Committed(_)
    ));
    check_roots(&game, 0, 20);
    resolve(&mut game, &mut id);
    check(&game, 1, 21);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        check(&copy, 1, 21);
        let mut id = 600;
        resolve(&mut copy, &mut id);
        check_roots(&copy, 4, 24);
        object_in(&copy, Some(A), ZoneKind::Graveyard, SIGIL);
    }
}
