//! A pending spell leaves its cast trigger above it. Only the chosen opposing
//! creature becomes ineligible to block while the static source remains.
use crate::common::{issued, issued_payment, pass, submit, wire_pack};
use crate::knight::{object_in, resolve, root};
use vizier_core::{ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    BlockAssignment, CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup, SimulationError, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const QUASIT: &str = "06cf7b77-ffd7-4192-903e-19bd06887ba1";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

fn fixture() -> MagicEngine {
    let pack = wire_pack(include_str!("bothersome_quasit.jsonl"));
    let cards = [
        (QUASIT, A, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Battlefield),
        (CRAB, B, ZoneKind::Battlefield),
        (MEMNITE, B, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (SHOCK, A, ZoneKind::Hand),
        (FOREST, A, ZoneKind::Library),
        (FOREST, B, ZoneKind::Library),
    ]
    .into_iter()
    .map(|(id, owner, zone)| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    MagicEngine::new_puzzle(
        MatchId([148; 16]),
        [148; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn permanent(game: &MagicEngine, oracle: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, oracle)
}

fn pending_roots(game: &MagicEngine) -> MagicEngine {
    let actor = root(game, A).unwrap();
    assert_eq!(actor.pending_target_decision().unwrap().authority, A);
    match root(game, B) {
        Ok(observer) => assert!(
            observer
                .pending_target_decision()
                .is_none_or(|decision| decision.authority == A)
        ),
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("unexpected observer result {error:?}"),
    }
    actor
}

fn cast(game: &mut MagicEngine) {
    let mut id = 1;
    let object = object_in(game, Some(A), ZoneKind::Hand, SHOCK);
    let outcome = issued(game, &mut id, A, &MagicCommand::CastSpell { object });
    let MagicOutcome::Suspended(target) = outcome else {
        panic!("expected spell target");
    };
    let actor = pending_roots(game);
    assert!(
        actor
            .pending_target_decision()
            .unwrap()
            .choose_single(Target::Player(B))
            .is_some()
    );
    let command = target.choose_single(Target::Player(B)).unwrap();
    let MagicOutcome::SuspendedPayment(payment) = issued(game, &mut id, A, &command) else {
        panic!("expected red payment");
    };
    let outcome = issued_payment(game, &payment, ClientCommandId(id));
    assert!(matches!(outcome, MagicOutcome::Committed(_)));
}

fn choose_and_resolve(game: &mut MagicEngine) {
    let pending = game.pending_target_decision().unwrap();
    assert_eq!(pending.authority, A);
    assert_eq!(pending.groups.len(), 1);
    assert_eq!(pending.groups[0].legal_targets.len(), 2);
    for id in [QUASIT, BEAR] {
        let target = Target::Object(permanent(game, id));
        assert!(pending.choose_single(target).is_none());
    }
    let choice = pending
        .choose_single(Target::Object(permanent(game, CRAB)))
        .unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, &mut id, A, &choice);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    resolve(game, &mut id);
    for viewer in [A, B] {
        let copy = root(game, viewer).unwrap();
        object_in(&copy, None, ZoneKind::Stack, SHOCK);
    }
    resolve(game, &mut id);
    object_in(game, Some(A), ZoneKind::Graveyard, SHOCK);
}

fn check_blocks(game: &mut MagicEngine) {
    let mut id = 100;
    for _ in 0..8 {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().priority == PriorityState::Unavailable {
            assert_eq!(flow.flow().turn.step, Some(StepKind::DeclareAttackers));
            break;
        }
        assert!(matches!(pass(game, &mut id), MagicOutcome::Committed(_)));
    }
    let attacker = permanent(game, BEAR);
    let attack = MagicCommand::DeclareAttackers {
        attackers: vec![attacker],
        defender: B,
        attacker_defenders: Vec::new(),
        bands: Vec::new(),
    };
    assert!(matches!(
        issued(game, &mut id, A, &attack),
        MagicOutcome::Committed(_)
    ));
    resolve(game, &mut id);
    let block = |blocker| MagicCommand::DeclareBlockers {
        blocks: vec![BlockAssignment { blocker, attacker }],
    };
    let forbidden = block(permanent(game, CRAB));
    let before = game.state().canonical_hash();
    assert!(matches!(
        submit(game, &mut id, B, forbidden),
        MagicOutcome::Rejected(CommandRejection::IllegalBlocker)
    ));
    assert_eq!(game.state().canonical_hash(), before);
    let allowed = block(permanent(game, MEMNITE));
    id += 1;
    let outcome = issued(game, &mut id, B, &allowed);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

#[test]
fn cast_trigger_goads_only_the_selected_blocker_in_both_roots() {
    let mut game = fixture();
    for viewer in [A, B] {
        root(&game, viewer).unwrap();
    }
    cast(&mut game);
    let mut actor = pending_roots(&game);
    choose_and_resolve(&mut actor);
    check_blocks(&mut actor);
    choose_and_resolve(&mut game);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        check_blocks(&mut copy);
    }
    check_blocks(&mut game);
}
