//! CR 122.1b, 602.2 and 702.83. Each counter supplies a separate trigger.
use crate::common::{issued, issued_payment, pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, OpenDecision, PuzzleCard,
    PuzzleSetup, Target,
};

const SOURCE: &str = include_str!("emissary_of_soulfire.jsonl");
const EMISSARY: &str = "bdacd7a4-3d14-45eb-85a6-33ee711b34af";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

fn check(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "exalted counter", stage);
    }
}

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![(BEARS, A, ZoneKind::Battlefield)];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((FOREST, player, ZoneKind::Library), 4));
        rows.push((EMISSARY, A, ZoneKind::Hand));
        for land in [PLAINS, ISLAND, FOREST] {
            rows.push((land, A, ZoneKind::Battlefield));
        }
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
        MatchId([183; 16]),
        [183; 32],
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
    (game, id)
}

fn enter(game: &mut MagicEngine, id: &mut u64) {
    let object = object_in(game, Some(A), ZoneKind::Hand, EMISSARY);
    let MagicOutcome::SuspendedPayment(payment) =
        issued(game, id, A, &MagicCommand::CastSpell { object })
    else {
        panic!("expected mana payment")
    };
    check(game, "mana payment");
    *id = game.pending_command_id().unwrap().0;
    let result = issued_payment(game, &payment, ClientCommandId(*id));
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    *id += 1;
    check(game, "spell");
    resolve(game, id);
    check(game, "energy trigger");
    resolve(game, id);
    check(game, "energy gained");
}

fn activate(game: &mut MagicEngine, id: &mut u64) {
    let source = object_in(game, None, ZoneKind::Battlefield, EMISSARY);
    let command = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: 1,
        },
    };
    assert!(matches!(
        issued(game, id, A, &command),
        MagicOutcome::Suspended(_)
    ));
    check(game, "choose controlled creature");
    let mut actor = root(game, A).unwrap();
    let mut resumed = actor.pending_command_id().unwrap().0;
    answer(&mut actor, &mut resumed);
    *id = game.pending_command_id().unwrap().0;
    answer(game, id);
    check(game, "energy paid");
    resolve(game, id);
    check(game, "counter placed");
}

fn answer(game: &mut MagicEngine, id: &mut u64) {
    let Some(OpenDecision::Targets(choice)) = game.open_decision() else {
        panic!("activation target")
    };
    let bear = object_in(game, None, ZoneKind::Battlefield, BEARS);
    let command = choice.choose_single(Target::Object(bear)).unwrap();
    let outcome = issued(game, id, A, &command);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn stats(game: &MagicEngine, expected: i64) {
    let bear = object_in(game, None, ZoneKind::Battlefield, BEARS);
    let current = game.current_characteristics(bear).unwrap();
    assert_eq!(current.power.unwrap().get(), expected);
    assert_eq!(current.toughness.unwrap().get(), expected);
}

#[test]
fn exalted_counters_resume_payment_target_and_independent_triggers() {
    let (mut game, mut id) = fixture();
    check(&game, "hand");
    enter(&mut game, &mut id);
    enter(&mut game, &mut id);
    let kind = vizier_magic_wire::counter_kind_id(vizier_content_magic::CounterKind::Exalted);
    for count in [1, 2] {
        activate(&mut game, &mut id);
        for viewer in [A, B] {
            let rebuilt = root(&game, viewer).unwrap();
            let bear = object_in(&rebuilt, None, ZoneKind::Battlefield, BEARS);
            let context = rebuilt.state().active_flow_context().unwrap();
            let (_, host) = context.objects().find(|(id, _)| *id == bear).unwrap();
            assert_eq!(host.counters[&kind].get(), count);
            assert!(
                host.keyword_counter_stamps
                    .as_ref()
                    .unwrap()
                    .contains_key(&kind)
            );
        }
    }
    stats(&game, 2);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut next = 1000;
        resolve(&mut copy, &mut next);
        resolve(&mut copy, &mut next);
        let bear = object_in(&copy, None, ZoneKind::Battlefield, BEARS);
        let command = MagicCommand::DeclareAttackers {
            attackers: vec![bear],
            defender: B,
            attacker_defenders: Vec::new(),
            bands: Vec::new(),
        };
        let result = issued(&mut copy, &mut next, A, &command);
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
        check(&copy, "two triggered instances");
        let mut ordered = root(&copy, A).unwrap();
        let pending = ordered.pending_trigger_order_decision().unwrap();
        assert_eq!(pending.candidates.len(), 2);
        let command = pending.choose(pending.candidates.clone()).unwrap();
        let mut next = ordered.pending_command_id().unwrap().0;
        let result = issued(&mut ordered, &mut next, A, &command);
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
        stats(&ordered, 2);
        check(&ordered, "both triggers on stack");
        for expected in [3, 4] {
            resolve(&mut ordered, &mut next);
            stats(&ordered, expected);
            for recipient in [A, B] {
                stats(&root(&ordered, recipient).unwrap(), expected);
            }
        }
    }
}
