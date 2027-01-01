//! A death trigger and its delayed trigger retain different incarnations
//! of one card. Exercise each continuation from either recipient's root.
use crate::{common, knight};
use vizier_content_magic::CounterKind;
use vizier_core::{ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, StepKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target, counter_kind_id,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CAT: &str = "5049da27-f38b-4fe6-a387-51510bd1f44e";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const REANIMATE: &str = "a044474a-cd72-4e9d-bd8d-a08f2de9cdc0";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

fn fixture() -> (MagicEngine, u64) {
    let pack = common::wire_pack(include_str!("lives.jsonl"));
    let mut rows = Vec::new();
    for card in [CAT, SHOCK, SHOCK, REANIMATE] {
        rows.push((card, A, ZoneKind::Hand));
    }
    // Either color can cover the generic mana. Leave enough of each for
    // both later spells whichever source the recipient chooses.
    for land in [SWAMP, SWAMP, SWAMP, SWAMP, MOUNTAIN, MOUNTAIN, MOUNTAIN] {
        rows.push((land, A, ZoneKind::Battlefield));
    }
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
        MatchId([131; 16]),
        [131; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    advance(&mut game, &mut id, A, PhaseKind::PrecombatMain, None);
    (game, id)
}

fn advance(
    game: &mut MagicEngine,
    id: &mut u64,
    player: PlayerId,
    phase: PhaseKind,
    step: Option<StepKind>,
) {
    for _ in 0..64 {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.normal_turn_player == player && turn.phase == phase && turn.step == step {
            return;
        }
        let result = common::advance_quietly(game, id);
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    }
    panic!("missing turn boundary");
}

fn cast(game: &mut MagicEngine, id: &mut u64, oracle: &str, target: Option<ObjectId>) {
    let object = knight::object_in(game, Some(A), ZoneKind::Hand, oracle);
    let mut result = common::issued(game, id, A, &MagicCommand::CastSpell { object });
    if let Some(target) = target {
        let MagicOutcome::Suspended(choice) = result else {
            panic!("target decision {result:?}");
        };
        let command = choice.choose_single(Target::Object(target)).unwrap();
        *id = game.pending_command_id().unwrap().0;
        result = common::issued(game, id, A, &command);
    }
    if let MagicOutcome::SuspendedPayment(payment) = result {
        *id = game.pending_command_id().unwrap().0;
        result = common::issued_payment(game, &payment, ClientCommandId(*id));
        *id += 1;
    }
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
}

fn check(game: &MagicEngine, count: Option<i64>) -> ObjectId {
    let cat = if count.is_some() {
        knight::object_in(game, None, ZoneKind::Battlefield, CAT)
    } else {
        knight::object_in(game, Some(A), ZoneKind::Graveyard, CAT)
    };
    let object = game.state().objects().get(cat).unwrap();
    assert_eq!(
        object
            .counters
            .get(&counter_kind_id(CounterKind::Revival))
            .map_or(0, |n| n.get()),
        count.unwrap_or(0)
    );
    cat
}

fn resolve_from_both(game: &mut MagicEngine, id: &mut u64, count: Option<i64>) {
    for viewer in [A, B] {
        let mut copy = knight::root(game, viewer).expect("stack root");
        let mut next = *id;
        knight::resolve(&mut copy, &mut next);
        check(&copy, count);
    }
    knight::resolve(game, id);
    check(game, count);
}

fn wait_for_return(game: &mut MagicEngine, id: &mut u64, active: PlayerId, count: Option<i64>) {
    for viewer in [A, B] {
        let mut copy = knight::root(game, viewer).expect("waiting effect root");
        check(&copy, None);
        let mut next = *id;
        advance(
            &mut copy,
            &mut next,
            active,
            PhaseKind::Ending,
            Some(StepKind::End),
        );
        check(&copy, None);
        knight::resolve(&mut copy, &mut next);
        check(&copy, count);
    }
    advance(game, id, active, PhaseKind::Ending, Some(StepKind::End));
    check(game, None);
    resolve_from_both(game, id, count);
    for viewer in [A, B] {
        check(&knight::root(game, viewer).unwrap(), count);
    }
}

fn die(game: &mut MagicEngine, id: &mut u64, count: i64) {
    let cat = check(game, Some(count));
    cast(game, id, SHOCK, Some(cat));
    resolve_from_both(game, id, None);
    resolve_from_both(game, id, None);
}

#[test]
fn printed_revival_retains_each_departure_through_the_next_end_step() {
    let (mut game, mut id) = fixture();
    for viewer in [A, B] {
        let mut copy = knight::root(&game, viewer).unwrap();
        let mut next = id;
        cast(&mut copy, &mut next, CAT, None);
        knight::resolve(&mut copy, &mut next);
        check(&copy, Some(8));
    }
    cast(&mut game, &mut id, CAT, None);
    resolve_from_both(&mut game, &mut id, Some(8));
    die(&mut game, &mut id, 8);
    wait_for_return(&mut game, &mut id, A, Some(7));
    // This death occurs after A's end step began (513.2).
    die(&mut game, &mut id, 7);
    wait_for_return(&mut game, &mut id, B, Some(6));
}

#[test]
fn printed_revival_never_follows_a_new_graveyard_incarnation() {
    let (mut game, mut id) = fixture();
    cast(&mut game, &mut id, CAT, None);
    knight::resolve(&mut game, &mut id);
    die(&mut game, &mut id, 8);
    let old = check(&game, None);
    cast(&mut game, &mut id, REANIMATE, Some(old));
    resolve_from_both(&mut game, &mut id, Some(0));
    let returned = check(&game, Some(0));
    cast(&mut game, &mut id, SHOCK, Some(returned));
    resolve_from_both(&mut game, &mut id, None);
    assert_ne!(old, check(&game, None));
    wait_for_return(&mut game, &mut id, A, None);
}
