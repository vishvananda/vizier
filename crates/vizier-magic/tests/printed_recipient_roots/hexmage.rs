//! A player's printed Hexmage removes every counter kind from an opposing permanent.
use crate::common::{finish_payment, pass, submit, wire_pack};
use crate::knight::{object_in, resolve, root};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PuzzleCard,
    PuzzleSetup, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SHIP: &str = "dfe8f77a-cc26-438b-92ae-2ca7a91f813b";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const HEXMAGE: &str = "fcb2a95b-cef0-4b29-8b2b-538f380aff2b";
const BAUBLE: &str = "17dbbca3-ac1c-4d4e-9618-3e66ac3ccd24";
const SOURCE: &str = include_str!("hexmage-sources.jsonl");

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![(SHIP, A, 2), (GIANT, A, 0), (HEXMAGE, B, 0), (BAUBLE, A, 1)];
    let mut cards = rows
        .drain(..)
        .map(|(oracle, owner, counters)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone: ZoneKind::Battlefield,
            tapped: false,
            plus_one_counters: counters,
            attached_to: None,
        })
        .collect::<Vec<_>>();
    for owner in [A, B] {
        for _ in 0..4 {
            cards.push(PuzzleCard {
                definition: pack.id_for_oracle(GIANT).unwrap(),
                owner,
                zone: ZoneKind::Library,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            });
        }
    }
    let mut game = MagicEngine::new_puzzle(
        MatchId([96; 16]),
        [96; 32],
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
        || game
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step
            .is_some()
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

fn counters(game: &MagicEngine, object: ObjectId) -> Vec<i64> {
    let flow = game.state().active_flow_context().unwrap();
    let state = flow.objects().find(|(id, _)| *id == object).unwrap().1;
    let mut values = state
        .counters
        .values()
        .map(|count| count.get())
        .collect::<Vec<_>>();
    values.sort_unstable();
    values
}

#[test]
fn printed_hexmage_sacrifice_and_all_counter_kinds_survive_recipient_roots() {
    let (mut game, mut id) = fixture();
    let ship = object_in(&game, None, ZoneKind::Battlefield, SHIP);
    let pilot = object_in(&game, None, ZoneKind::Battlefield, GIANT);
    let MagicOutcome::SuspendedPayment(payment) = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: ship,
                ability_ordinal: 0,
            },
        },
    ) else {
        panic!("Station payment")
    };
    let result = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![pilot],
            },
        },
    );
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    resolve(&mut game, &mut id);
    assert_eq!(counters(&game, ship), vec![2, 3]);
    let bauble = object_in(&game, None, ZoneKind::Battlefield, BAUBLE);
    assert_eq!(counters(&game, bauble), vec![1]);
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    let hexmage = object_in(&game, None, ZoneKind::Battlefield, HEXMAGE);
    let MagicOutcome::Suspended(choice) = submit(
        &mut game,
        &mut id,
        B,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: hexmage,
                ability_ordinal: 1,
            },
        },
    ) else {
        panic!("Hexmage target choice")
    };
    assert!(choice.choose_single(Target::Object(ship)).is_some());
    let mut actor = root(&game, B).expect("B target decision root");
    let ship = object_in(&actor, None, ZoneKind::Battlefield, SHIP);
    let choice = actor.pending_target_decision().expect("target decision");
    let mut actor_id = actor.pending_command_id().unwrap().0;
    let result = submit(
        &mut actor,
        &mut actor_id,
        B,
        choice.choose_single(Target::Object(ship)).unwrap(),
    );
    finish_payment(&mut actor, &mut actor_id, result);
    object_in(&actor, Some(B), ZoneKind::Graveyard, HEXMAGE);
    assert_eq!(
        counters(&actor, ship),
        vec![2, 3],
        "cost paid before effect"
    );
    for viewer in [A, B] {
        let mut resumed = root(&actor, viewer).expect("paid ability root");
        let target = object_in(&resumed, None, ZoneKind::Battlefield, SHIP);
        assert_eq!(counters(&resumed, target), vec![2, 3]);
        object_in(&resumed, Some(B), ZoneKind::Graveyard, HEXMAGE);
        let mut resumed_id = 3000;
        resolve(&mut resumed, &mut resumed_id);
        assert!(counters(&resumed, target).is_empty());
        let bauble = object_in(&resumed, None, ZoneKind::Battlefield, BAUBLE);
        assert_eq!(counters(&resumed, bauble), vec![1]);
        let flow = resumed.state().active_flow_context().unwrap();
        let state = flow.objects().find(|(id, _)| *id == target).unwrap().1;
        let ObjectRole::Permanent(permanent) = &state.role else {
            panic!("ship permanent")
        };
        assert_eq!(permanent.base_controller, A);
        let creature = resumed
            .card_pack()
            .catalog()
            .registries
            .card_types
            .id_for("Creature")
            .unwrap();
        assert!(
            !resumed
                .current_characteristics(target)
                .unwrap()
                .type_line
                .card_types
                .contains(&creature)
        );
    }
}
