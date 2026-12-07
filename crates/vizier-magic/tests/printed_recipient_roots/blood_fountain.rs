//! Blood Fountain's printed Blood payment and bounded return across recipient roots.
use crate::common::{finish_payment, pass, region, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PuzzleCard,
    PuzzleSetup, Target, TargetSelection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const FOUNTAIN: &str = "abfa5753-8c02-4e2f-8f98-b0636907293a";
const BEAR: &str = "32c10a3e-85b0-49af-9b23-81d0b7e407df";
const GRIZZLY: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const SOURCE: &str = include_str!("blood-fountain-sources.jsonl");

fn fixture(return_mode: bool) -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (
            FOUNTAIN,
            A,
            if return_mode {
                ZoneKind::Battlefield
            } else {
                ZoneKind::Hand
            },
        ),
        (SWAMP, A, ZoneKind::Battlefield),
        (GIANT, A, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Battlefield), 3));
    if return_mode {
        rows.extend([
            (BEAR, A, ZoneKind::Graveyard),
            (GIANT, A, ZoneKind::Graveyard),
            (GRIZZLY, A, ZoneKind::Graveyard),
        ]);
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
        MatchId([97; 16]),
        [97; 32],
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

fn battlefield(game: &MagicEngine) -> Vec<ObjectId> {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
        .unwrap()
        .to_vec()
}

#[test]
fn printed_blood_fountain_payment_and_bounded_return_survive_recipient_roots() {
    let (mut game, mut id) = fixture(false);
    tap_mana(&mut game, &mut id, A, SWAMP, 1);
    let fountain = object_in(&game, Some(A), ZoneKind::Hand, FOUNTAIN);
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: fountain },
    );
    finish_payment(&mut game, &mut id, outcome);
    resolve(&mut game, &mut id);
    let before_token = battlefield(&game);
    resolve(&mut game, &mut id); // Fountain's entry trigger creates Blood.
    let blood = battlefield(&game)
        .into_iter()
        .find(|object| !before_token.contains(object))
        .expect("printed Blood token");
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 1);
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: blood,
                ability_ordinal: 0,
            },
        },
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
    view_roundtrip_and_root(&game, B, "blood", "pending-payment");
    let battlefield_with_blood = battlefield(&game).len();
    let mut owner = root(&game, A).expect("payer root with held payment");
    let pending = owner.pending_payment().expect("held Blood payment");
    let discard = object_in(&owner, Some(A), ZoneKind::Hand, GIANT);
    let mut owner_id = owner.pending_command_id().unwrap().0;
    let result = submit(
        &mut owner,
        &mut owner_id,
        A,
        MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![discard],
            },
        },
    );
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    assert_eq!(
        region(&owner, A, ZoneKind::Graveyard).len(),
        1,
        "discard is paid before draw"
    );
    assert_eq!(
        battlefield(&owner).len(),
        battlefield_with_blood - 1,
        "Blood sacrificed as cost"
    );
    assert!(
        region(&owner, A, ZoneKind::Hand).is_empty(),
        "draw has not resolved"
    );
    for viewer in [A, B] {
        let mut resumed = root(&owner, viewer).expect("paid ability recipient root");
        let mut resumed_id = 2000;
        resolve(&mut resumed, &mut resumed_id);
        assert_eq!(region(&resumed, A, ZoneKind::Graveyard).len(), 1);
        assert_eq!(region(&resumed, A, ZoneKind::Hand).len(), 1);
        assert_eq!(region(&resumed, A, ZoneKind::Library).len(), 3);
        object_in(&resumed, Some(A), ZoneKind::Hand, BEAR);
        object_in(&resumed, Some(A), ZoneKind::Graveyard, GIANT);
    }

    let (mut game, mut id) = fixture(true);
    tap_mana(&mut game, &mut id, A, SWAMP, 1);
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 3);
    let fountain = object_in(&game, None, ZoneKind::Battlefield, FOUNTAIN);
    let grave = region(&game, A, ZoneKind::Graveyard);
    assert_eq!(grave.len(), 3);
    let first = object_in(&game, Some(A), ZoneKind::Graveyard, BEAR);
    let second = object_in(&game, Some(A), ZoneKind::Graveyard, GIANT);
    let MagicOutcome::Suspended(choice) = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: fountain,
                ability_ordinal: 1,
            },
        },
    ) else {
        panic!("return target decision")
    };
    let group = &choice.groups[0];
    assert_eq!(group.maximum, 2);
    assert!(
        grave
            .iter()
            .all(|object| group.legal_targets.contains(&Target::Object(*object)))
    );
    let result = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::ChooseTargets {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            groups: vec![TargetSelection {
                group_id: group.id,
                targets: vec![Target::Object(first), Target::Object(second)],
                divisions: Vec::new(),
            }],
        },
    );
    finish_payment(&mut game, &mut id, result);
    // The Fountain was sacrificed for the activation; both selected creatures are still in the graveyard until resolution.
    assert_eq!(region(&game, A, ZoneKind::Graveyard).len(), 4);
    for viewer in [A, B] {
        let mut resumed = root(&game, viewer).expect("return ability recipient root");
        let mut resumed_id = 4000;
        resolve(&mut resumed, &mut resumed_id);
        assert_eq!(region(&resumed, A, ZoneKind::Hand).len(), 3); // original Giant plus the two selected creatures
        assert_eq!(region(&resumed, A, ZoneKind::Graveyard).len(), 2); // Fountain and the unselected creature
        object_in(&resumed, Some(A), ZoneKind::Graveyard, FOUNTAIN);
        object_in(&resumed, Some(A), ZoneKind::Graveyard, GRIZZLY);
        object_in(&resumed, Some(A), ZoneKind::Hand, BEAR);
        object_in(&resumed, Some(A), ZoneKind::Hand, GIANT);
    }
}
