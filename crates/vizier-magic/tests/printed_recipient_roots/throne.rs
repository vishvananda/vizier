//! Printed Throne's four distinct Craft material roles through recipient roots.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, StepKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PuzzleCard,
    PuzzleSetup, Target,
};
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const THRONE: &str = "a7c96442-706b-4fd8-9b38-052872dafe58";
const MULTI: &str = "d50b1d2e-1825-432a-ab73-068fdc356f50";
const DINO: &str = "20e65887-c68c-4dc0-b74b-9ce093f40b06";
const PIRATE: &str = "343ecf2f-0bbc-4840-8fb3-f5f61b26e76f";
const OTHER_PIRATE: &str = "38f66ef9-6afc-478b-a1d4-a9d42c31dfc9";
const VAMPIRE: &str = "6cfd9d88-f450-4408-bbe2-94a2d295b24a";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const FERVOR: &str = "8e0cea9c-3110-4728-9378-76849e33bb90";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const RUNECLAW: &str = "ec49dfcf-d16d-4621-af4b-4a6f09043221";
const CRYPT: &str = "1573f7f9-672c-421a-b1ac-3d0d8aea59ca";

fn fixture(with_unlinked_exile: bool) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("throne-sources.jsonl"));
    let mut rows = vec![
        (THRONE, A, ZoneKind::Battlefield),
        (MULTI, A, ZoneKind::Battlefield),
        (DINO, A, ZoneKind::Graveyard),
        (PIRATE, A, ZoneKind::Battlefield),
        (OTHER_PIRATE, A, ZoneKind::Battlefield),
        (VAMPIRE, A, ZoneKind::Graveyard),
        (VAMPIRE, B, ZoneKind::Graveyard),
        (FERVOR, A, ZoneKind::Battlefield),
        (BEAR, B, ZoneKind::Battlefield),
        (RUNECLAW, B, ZoneKind::Battlefield),
    ];
    if with_unlinked_exile {
        rows.push((CRYPT, A, ZoneKind::Battlefield));
        rows.push((BEAR, B, ZoneKind::Graveyard));
    }
    rows.extend(std::iter::repeat_n((PLAINS, A, ZoneKind::Battlefield), 4));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((PLAINS, player, ZoneKind::Library), 4));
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
    let mut engine = MagicEngine::new_puzzle(
        MatchId([171; 16]),
        [171; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while engine
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
        || engine
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step
            .is_some()
    {
        assert!(matches!(
            pass(&mut engine, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    if with_unlinked_exile {
        let crypt = object_in(&engine, None, ZoneKind::Battlefield, CRYPT);
        let MagicOutcome::Suspended(choice) = submit(
            &mut engine,
            &mut id,
            A,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source: crypt,
                    ability_ordinal: 0,
                },
            },
        ) else {
            panic!("Tormod's Crypt target choice");
        };
        id = engine.pending_command_id().unwrap().0;
        let outcome = submit(
            &mut engine,
            &mut id,
            A,
            choice.choose_single(Target::Player(B)).unwrap(),
        );
        finish_payment(&mut engine, &mut id, outcome);
        resolve(&mut engine, &mut id);
        object_in(&engine, None, ZoneKind::Exile, BEAR);
    }
    tap_mana(&mut engine, &mut id, A, PLAINS, 4);
    (engine, id)
}

fn chosen(engine: &MagicEngine, last: &str) -> Vec<ObjectId> {
    vec![
        object_in(engine, None, ZoneKind::Battlefield, MULTI),
        object_in(engine, Some(A), ZoneKind::Graveyard, DINO),
        object_in(engine, None, ZoneKind::Battlefield, PIRATE),
        if last == VAMPIRE {
            object_in(engine, Some(A), ZoneKind::Graveyard, VAMPIRE)
        } else {
            object_in(engine, None, ZoneKind::Battlefield, OTHER_PIRATE)
        },
    ]
}

#[test]
fn printed_throne_craft_payment_and_distinct_roles_survive_recipient_roots() {
    let (mut engine, mut id) = fixture(false);
    let throne = object_in(&engine, None, ZoneKind::Battlefield, THRONE);
    let MagicOutcome::SuspendedPayment(payment) = submit(
        &mut engine,
        &mut id,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: throne,
                ability_ordinal: 1,
            },
        },
    ) else {
        panic!("printed Craft must offer its exact payment");
    };
    assert_eq!(payment.player, A);
    for viewer in [A, B] {
        view_roundtrip_and_root(&engine, viewer, "Throne", "Craft payment");
    }

    let mut invalid = root(&engine, A).expect("independent Craft payer");
    let pending = invalid.pending_payment().expect("retained Craft payment");
    let wrong = chosen(&invalid, OTHER_PIRATE);
    let mut command = invalid.pending_command_id().unwrap().0;
    let rejected = submit(
        &mut invalid,
        &mut command,
        A,
        MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: ManaPaymentChoice::AutoPay { sacrifices: wrong },
        },
    );
    assert!(
        matches!(rejected, MagicOutcome::Rejected(_)),
        "missing Vampire must fail: {rejected:?}"
    );

    let mut foreign = root(&engine, A).expect("independent payer for foreign near miss");
    let pending = foreign.pending_payment().expect("retained Craft payment");
    let mut wrong_owner = chosen(&foreign, VAMPIRE);
    *wrong_owner.last_mut().unwrap() = object_in(&foreign, Some(B), ZoneKind::Graveyard, VAMPIRE);
    let mut command = foreign.pending_command_id().unwrap().0;
    let rejected = submit(
        &mut foreign,
        &mut command,
        A,
        MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: wrong_owner,
            },
        },
    );
    assert!(
        matches!(rejected, MagicOutcome::Rejected(_)),
        "opponent's Vampire must fail: {rejected:?}"
    );

    let mut paid = root(&engine, A).expect("payer root before valid payment");
    let pending = paid.pending_payment().expect("retained Craft payment");
    let materials = chosen(&paid, VAMPIRE);
    let mut command = paid.pending_command_id().unwrap().0;
    let outcome = submit(
        &mut paid,
        &mut command,
        A,
        MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: materials,
            },
        },
    );
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "paid Craft: {outcome:?}"
    );
    for oracle in [THRONE, MULTI, DINO, PIRATE, VAMPIRE] {
        object_in(&paid, None, ZoneKind::Exile, oracle);
    }
    object_in(&paid, None, ZoneKind::Battlefield, OTHER_PIRATE);
    object_in(&paid, Some(B), ZoneKind::Graveyard, VAMPIRE);
    for viewer in [A, B] {
        view_roundtrip_and_root(&paid, viewer, "Throne", "paid Craft on stack");
        let mut replay = root(&paid, viewer).expect("paid Craft independent root");
        let mut command = 3000 + u64::from(viewer.0) * 100;
        resolve(&mut replay, &mut command);
        let transformed = object_in(&replay, None, ZoneKind::Battlefield, THRONE);
        let current = replay.current_characteristics(transformed).unwrap();
        let catalog = replay.card_pack().catalog();
        let card = catalog
            .card(replay.card_pack().id_for_oracle(THRONE).unwrap())
            .unwrap();
        assert_eq!(current.name, catalog.face(card.faces[1]).unwrap().name);
        for oracle in [MULTI, DINO, PIRATE, VAMPIRE] {
            object_in(&replay, None, ZoneKind::Exile, oracle);
        }
        object_in(&replay, None, ZoneKind::Battlefield, OTHER_PIRATE);
        object_in(&replay, Some(B), ZoneKind::Graveyard, VAMPIRE);
    }
}

fn crafted_ready_to_attack() -> (MagicEngine, u64) {
    let (mut engine, mut id) = fixture(true);
    let throne = object_in(&engine, None, ZoneKind::Battlefield, THRONE);
    let MagicOutcome::SuspendedPayment(payment) = submit(
        &mut engine,
        &mut id,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: throne,
                ability_ordinal: 1,
            },
        },
    ) else {
        panic!("printed Craft payment");
    };
    let materials = chosen(&engine, VAMPIRE);
    let result = submit(
        &mut engine,
        &mut id,
        A,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: materials,
            },
        },
    );
    assert!(
        matches!(result, MagicOutcome::Committed(_)),
        "Craft payment: {result:?}"
    );
    resolve(&mut engine, &mut id);
    for _ in 0..12 {
        if engine
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step
            == Some(StepKind::DeclareAttackers)
        {
            return (engine, id);
        }
        let result = pass(&mut engine, &mut id);
        assert!(
            matches!(result, MagicOutcome::Committed(_)),
            "advance to combat: {result:?}"
        );
    }
    panic!("no declare attackers step");
}

fn after_opponent_sacrifice() -> MagicEngine {
    let (mut engine, mut id) = crafted_ready_to_attack();
    let captain = object_in(&engine, None, ZoneKind::Battlefield, THRONE);
    let result = submit(
        &mut engine,
        &mut id,
        A,
        MagicCommand::DeclareAttackers {
            attackers: vec![captain],
            defender: B,
            bands: Vec::new(),
            attacker_defenders: Vec::new(),
        },
    );
    assert!(
        matches!(result, MagicOutcome::Committed(_)),
        "attack: {result:?}"
    );
    for _ in 0..8 {
        if engine.pending_object_group_decision().is_some() {
            break;
        }
        let result = pass(&mut engine, &mut id);
        assert!(
            matches!(
                result,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
            ),
            "advance to sacrifice: {result:?}"
        );
    }
    let sacrifice = engine
        .pending_object_group_decision()
        .expect("opponent sacrifice choice");
    assert_eq!(sacrifice.player, B);
    assert_eq!((sacrifice.minimum, sacrifice.maximum), (1, 1));
    assert_eq!(sacrifice.candidates.len(), 2);
    for viewer in [A, B] {
        view_roundtrip_and_root(&engine, viewer, "Throne", "opponent sacrifice");
    }
    let mut chooser = root(&engine, B).expect("sacrifice chooser root");
    let decision = chooser
        .pending_object_group_decision()
        .expect("restored sacrifice");
    let victim = object_in(&chooser, None, ZoneKind::Battlefield, BEAR);
    let mut command = chooser.pending_command_id().unwrap().0;
    let result = submit(
        &mut chooser,
        &mut command,
        B,
        decision.choose(vec![victim]).unwrap(),
    );
    assert!(
        matches!(
            result,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
        ),
        "sacrifice: {result:?}"
    );
    object_in(&chooser, Some(B), ZoneKind::Graveyard, BEAR);
    object_in(&chooser, None, ZoneKind::Battlefield, RUNECLAW);
    chooser
}

#[test]
fn printed_throne_sacrifice_then_linked_choice_survives_recipient_roots() {
    let engine = after_opponent_sacrifice();
    let decision = engine
        .pending_object_group_decision()
        .expect("optional linked Craft return");
    assert_eq!(decision.player, A);
    assert_eq!((decision.minimum, decision.maximum), (0, 1));
    let linked = object_in(&engine, None, ZoneKind::Exile, DINO);
    let unlinked = object_in(&engine, None, ZoneKind::Exile, BEAR);
    assert!(decision.candidates.contains(&linked));
    assert!(!decision.candidates.contains(&unlinked));
    assert!(
        decision.choose(vec![unlinked]).is_none(),
        "unrelated exiled Bear cannot be returned"
    );
    for viewer in [A, B] {
        view_roundtrip_and_root(&engine, viewer, "Throne", "linked return choice");
    }
    for accept in [false, true] {
        let mut chosen = root(&engine, A).expect("linked-choice owner root");
        let decision = chosen.pending_object_group_decision().unwrap();
        let linked = object_in(&chosen, None, ZoneKind::Exile, DINO);
        let mut id = chosen.pending_command_id().unwrap().0;
        let result = submit(
            &mut chosen,
            &mut id,
            A,
            decision
                .choose(if accept { vec![linked] } else { Vec::new() })
                .unwrap(),
        );
        assert!(
            matches!(result, MagicOutcome::Committed(_)),
            "optional return: {result:?}"
        );
        object_in(&chosen, None, ZoneKind::Exile, BEAR);
        if accept {
            let returned = object_in(&chosen, None, ZoneKind::Battlefield, DINO);
            let flow = chosen.state().active_flow_context().unwrap();
            let object = flow.objects().find(|(id, _)| *id == returned).unwrap().1;
            assert!(matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.tapped));
            assert!(
                flow.flow()
                    .combat
                    .as_ref()
                    .unwrap()
                    .attackers
                    .iter()
                    .any(|entry| entry.attacker == returned)
            );
        } else {
            object_in(&chosen, None, ZoneKind::Exile, DINO);
        }
        for viewer in [A, B] {
            view_roundtrip_and_root(&chosen, viewer, "Throne", "completed linked choice");
        }
    }
}
