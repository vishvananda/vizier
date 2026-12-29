//! Printed Mishra grants ward and graveyard unearth across recipient roots.
use crate::common::{issued, issued_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice,
    PaymentSelection, PuzzleCard, PuzzleSetup, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const MISHRA: &str = "3be40d81-9be5-4f39-8ce4-920c26cf2748";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";

fn fixture(ward: bool) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("mak_fawa_sources.jsonl"));
    let mut rows = vec![
        (MISHRA, A, ZoneKind::Battlefield),
        (
            MEMNITE,
            A,
            if ward {
                ZoneKind::Battlefield
            } else {
                ZoneKind::Graveyard
            },
        ),
        (BEAR, B, ZoneKind::Battlefield),
        (SHOCK, B, ZoneKind::Hand),
        (SWAMP, A, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (PLAINS, A, ZoneKind::Battlefield),
        (MOUNTAIN, B, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((PLAINS, player, ZoneKind::Library), 5));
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
        MatchId([217; 16]),
        [217; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..20 {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.phase == PhaseKind::PrecombatMain && flow.flow().turn.step.is_none() {
            return (game, id);
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("main phase");
}

fn views(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "Mishra, Tamer of Mak Fawa", stage);
    }
}

fn stack(game: &MagicEngine) -> Vec<ObjectId> {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Stack, None).unwrap())
        .unwrap()
        .to_vec()
}

fn pay_mana(game: &mut MagicEngine, id: &mut u64, player: PlayerId, outcome: &MagicOutcome) {
    if let MagicOutcome::SuspendedPayment(_) = outcome {
        views(game, "mana payment");
        *game = root(game, player).expect("payment authority root");
        let payment = game.pending_payment().expect("restored payment");
        *id = game.pending_command_id().unwrap().0;
        assert!(matches!(
            issued_payment(game, &payment, ClientCommandId(*id)),
            MagicOutcome::Committed(_)
        ));
        *id += 1;
    } else {
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "payment: {outcome:?}"
        );
    }
}

fn resolve(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..2 {
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
}

fn advance(game: &mut MagicEngine, id: &mut u64, desired: StepKind) {
    for _ in 0..80 {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.step == Some(desired) {
            return;
        }
        let active = turn.player.active().expect("active player");
        let outcome = match flow.flow().priority {
            PriorityState::Window { .. } => pass(game, id),
            PriorityState::Unavailable => match turn.step {
                Some(StepKind::DeclareAttackers) => submit(
                    game,
                    id,
                    active,
                    MagicCommand::DeclareAttackers {
                        attackers: Vec::new(),
                        defender: if active == A { B } else { A },
                        attacker_defenders: Vec::new(),
                        bands: Vec::new(),
                    },
                ),
                Some(StepKind::DeclareBlockers) => submit(
                    game,
                    id,
                    if active == A { B } else { A },
                    MagicCommand::DeclareBlockers { blocks: Vec::new() },
                ),
                step => panic!("unexpected turn step: {step:?}"),
            },
            PriorityState::TriggerPlacement { .. } => panic!("unexpected trigger placement"),
        };
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "advance: {outcome:?}"
        );
    }
    panic!("requested step");
}

#[test]
fn printed_mishra_grants_artifact_unearth_across_recipient_roots() {
    let (initial, _) = fixture(false);
    views(&initial, "artifact in graveyard");
    for viewer in [A, B] {
        let mut game = root(&initial, viewer).expect("graveyard independent root");
        let mut id = 1000 + u64::from(viewer.0) * 100;
        let card = object_in(&game, Some(A), ZoneKind::Graveyard, MEMNITE);
        let source = object_in(&game, None, ZoneKind::Battlefield, MISHRA);
        let ordinal = game
            .effective_granted_activation_ordinal(card, source, 1)
            .expect("Mishra's graveyard ability");
        tap_mana(&mut game, &mut id, A, SWAMP, 1);
        tap_mana(&mut game, &mut id, A, MOUNTAIN, 1);
        tap_mana(&mut game, &mut id, A, PLAINS, 1);
        let outcome = issued(
            &mut game,
            &mut id,
            A,
            &MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source: card,
                    ability_ordinal: ordinal,
                },
            },
        );
        pay_mana(&mut game, &mut id, A, &outcome);
        views(&game, "unearth ability on stack");
        for observer in [A, B] {
            let mut branch = root(&game, observer).expect("unearth stack root");
            let mut next = 3000 + u64::from(observer.0) * 100;
            resolve(&mut branch, &mut next);
            let returned = object_in(&branch, None, ZoneKind::Battlefield, MEMNITE);
            let haste = branch
                .card_pack()
                .catalog()
                .registries
                .keywords
                .id_for("Haste")
                .unwrap();
            assert!(
                branch
                    .current_characteristics(returned)
                    .unwrap()
                    .keywords
                    .contains(&haste)
            );
            views(&branch, "artifact returned");
            advance(&mut branch, &mut next, StepKind::DeclareAttackers);
            let returned = object_in(&branch, None, ZoneKind::Battlefield, MEMNITE);
            assert!(matches!(
                issued(
                    &mut branch,
                    &mut next,
                    A,
                    &MagicCommand::DeclareAttackers {
                        attackers: vec![returned],
                        defender: B,
                        attacker_defenders: Vec::new(),
                        bands: Vec::new(),
                    }
                ),
                MagicOutcome::Committed(_)
            ));
            advance(&mut branch, &mut next, StepKind::DeclareBlockers);
            assert!(matches!(
                submit(
                    &mut branch,
                    &mut next,
                    B,
                    MagicCommand::DeclareBlockers { blocks: Vec::new() }
                ),
                MagicOutcome::Committed(_)
            ));
            advance(&mut branch, &mut next, StepKind::End);
            assert_eq!(stack(&branch).len(), 1, "unearth end-step trigger");
            resolve(&mut branch, &mut next);
            object_in(&branch, None, ZoneKind::Exile, MEMNITE);
            assert_eq!(branch.state().root_instance().players[&B].life.get(), 19);
            views(&branch, "attacked then exiled");
            for final_viewer in [A, B] {
                let final_root = root(&branch, final_viewer).expect("unearth final root");
                object_in(&final_root, None, ZoneKind::Exile, MEMNITE);
            }
        }
    }
}

fn ward_trigger(game: &mut MagicEngine, id: &mut u64) {
    // B responds to A's main-phase priority with an actual targeted Shock.
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    tap_mana(game, id, B, MOUNTAIN, 1);
    let shock = object_in(game, Some(B), ZoneKind::Hand, SHOCK);
    assert!(matches!(
        issued(game, id, B, &MagicCommand::CastSpell { object: shock }),
        MagicOutcome::Suspended(_)
    ));
    views(game, "Shock target choice");
    *game = root(game, B).expect("target authority root");
    let choice = game.pending_target_decision().expect("Shock target");
    let target = object_in(game, None, ZoneKind::Battlefield, MEMNITE);
    let command = choice
        .choose_single(Target::Object(target))
        .expect("legal artifact creature");
    *id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, id, B, &command);
    pay_mana(game, id, B, &outcome);
    assert_eq!(stack(game).len(), 2, "Shock and the granted ward trigger");
}

fn resolve_ward_to_payment(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..4 {
        if game.pending_payment().is_some() {
            return;
        }
        let outcome = pass(game, id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedPayment(_)
            ),
            "ward: {outcome:?}"
        );
    }
    panic!("ward sacrifice payment");
}

#[test]
fn printed_mishra_granted_ward_sacrifice_can_be_paid_or_declined() {
    let (mut initial, mut id) = fixture(true);
    ward_trigger(&mut initial, &mut id);
    views(&initial, "Shock and ward on stack");
    for viewer in [A, B] {
        let mut ward = root(&initial, viewer).expect("ward stack root");
        let mut next = 5000 + u64::from(viewer.0) * 100;
        resolve_ward_to_payment(&mut ward, &mut next);
        views(&ward, "ward payment decision");
        for pay in [false, true] {
            let mut payer = root(&ward, B).expect("ward payer root");
            let payment = payer.pending_payment().expect("ward payment");
            assert_eq!(payment.player, B);
            let own = object_in(&payer, None, ZoneKind::Battlefield, BEAR);
            let protected = object_in(&payer, None, ZoneKind::Battlefield, MEMNITE);
            assert!(payment.sacrifices.contains(&own));
            assert!(!payment.sacrifices.contains(&protected));
            let mut pid = payer.pending_command_id().unwrap().0;
            let choice = if pay {
                ManaPaymentChoice::Pay(PaymentSelection {
                    sacrifices: vec![own],
                    ..PaymentSelection::default()
                })
            } else {
                ManaPaymentChoice::Cancel
            };
            let command = MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice,
            };
            assert!(matches!(
                issued(&mut payer, &mut pid, B, &command),
                MagicOutcome::Committed(_)
            ));
            views(&payer, "ward payment resolved");
            for observer in [A, B] {
                let mut branch = root(&payer, observer).expect("ward continuation root");
                let mut bid = 7000 + u64::from(observer.0) * 100;
                if pay {
                    object_in(&branch, Some(B), ZoneKind::Graveyard, BEAR);
                    assert_eq!(stack(&branch).len(), 1);
                    resolve(&mut branch, &mut bid);
                    object_in(&branch, Some(A), ZoneKind::Graveyard, MEMNITE);
                } else {
                    object_in(&branch, None, ZoneKind::Battlefield, BEAR);
                    object_in(&branch, None, ZoneKind::Battlefield, MEMNITE);
                    object_in(&branch, Some(B), ZoneKind::Graveyard, SHOCK);
                    assert!(stack(&branch).is_empty());
                }
                object_in(&branch, None, ZoneKind::Battlefield, MISHRA);
                views(&branch, "ward and Shock resolved");
            }
        }
    }
}
