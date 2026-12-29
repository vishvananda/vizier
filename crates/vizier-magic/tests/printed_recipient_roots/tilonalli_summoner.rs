//! Printed attack payment, created tokens, and delayed exile across recipient roots.
use crate::common::{issued, pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, ObjectRole, StepKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PaymentSelection, PuzzleCard,
    PuzzleSetup,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SUMMONER: &str = "830d3450-18e7-4bac-b330-3906ef5e4514";
const AUGMENTER: &str = "1782bfd7-7d8f-4ed2-9d45-ba9adb41e996";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

fn fixture(blessing: bool) -> MagicEngine {
    let pack = wire_pack(include_str!("tilonalli_summoner_sources.jsonl"));
    let mut rows = vec![
        (SUMMONER, A, ZoneKind::Battlefield),
        (AUGMENTER, B, ZoneKind::Battlefield),
    ];
    // Eight permanents before creating two tokens crosses the ascend threshold.
    rows.extend(std::iter::repeat_n(
        (MOUNTAIN, A, ZoneKind::Battlefield),
        if blessing { 7 } else { 3 },
    ));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (MOUNTAIN, player, ZoneKind::Library),
            4,
        ));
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
    MagicEngine::new_puzzle(
        MatchId([139; 16]),
        [139; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn views(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "Tilonalli's Summoner", stage);
    }
}

fn advance(game: &mut MagicEngine, id: &mut u64, desired: StepKind) {
    for _ in 0..60 {
        if game.state().active_flow_context().unwrap().flow().turn.step == Some(desired) {
            return;
        }
        if let Some(choice) = game.pending_value_decision() {
            assert_eq!(choice.authority, B);
            let command = MagicCommand::ChooseValue {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                value: DecisionValue::Bool(false),
            };
            *id = game.pending_command_id().unwrap().0;
            assert!(matches!(
                issued(game, id, B, &command),
                MagicOutcome::Committed(_)
            ));
        } else {
            let out = pass(game, id);
            assert!(
                matches!(
                    out,
                    MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
                ),
                "advance to {desired:?}: {out:?}"
            );
        }
    }
    panic!("step {desired:?} not reached");
}

fn attack(game: &mut MagicEngine, id: &mut u64) {
    let attacker = object_in(game, None, ZoneKind::Battlefield, SUMMONER);
    let command = MagicCommand::DeclareAttackers {
        attackers: vec![attacker],
        defender: B,
        bands: Vec::new(),
        attacker_defenders: Vec::new(),
    };
    assert!(matches!(
        issued(game, id, A, &command),
        MagicOutcome::Committed(_)
    ));
}

fn token_ids(game: &MagicEngine, owner: PlayerId) -> Vec<ObjectId> {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
        .unwrap()
        .iter()
        .copied()
        .filter(|object| {
            flow.objects()
                .any(|(id, state)| id == *object && state.is_token())
                && game.current_characteristics(*object).unwrap().controller == Some(owner)
        })
        .collect()
}

fn assert_created(game: &MagicEngine) {
    let tokens = token_ids(game, A);
    assert_eq!(tokens.len(), 2);
    let subtype = game
        .card_pack()
        .catalog()
        .registries
        .subtypes
        .id_for("Elemental")
        .unwrap();
    let flow = game.state().active_flow_context().unwrap();
    for object in tokens {
        let state = flow.objects().find(|(id, _)| *id == object).unwrap().1;
        assert!(matches!(&state.role, ObjectRole::Permanent(permanent) if permanent.tapped));
        assert!(
            flow.flow()
                .combat
                .as_ref()
                .unwrap()
                .attackers
                .iter()
                .any(|attack| attack.attacker == object && attack.defending_player == B)
        );
        let c = game.current_characteristics(object).unwrap();
        assert_eq!(c.controller, Some(A));
        assert_eq!(c.power.unwrap().get(), 1);
        assert_eq!(c.toughness.unwrap().get(), 1);
        assert!(c.type_line.subtypes.contains(&subtype));
    }
}

fn resolve_to_payment(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..8 {
        if let Some(payment) = game.pending_payment() {
            assert_eq!(payment.player, A);
            assert_eq!(payment.authority, A);
            assert!(payment.cancelable);
            return;
        }
        let out = pass(game, id);
        assert!(
            matches!(
                out,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedPayment(_)
            ),
            "resolving trigger: {out:?}"
        );
    }
    panic!("optional payment missing");
}

fn choose_x_and_pay(game: &mut MagicEngine) {
    views(game, "optional payment");
    let mut payer = root(game, A).expect("payer's payment root");
    let payment = payer
        .pending_payment()
        .expect("recipient root retains its own payment");
    assert_eq!(payment.player, A);
    assert_eq!(payment.authority, A);
    let mountain = payer.card_pack().id_for_oracle(MOUNTAIN).unwrap();
    let flow = payer.state().active_flow_context().unwrap();
    let mut sources = Vec::new();
    for offer in &payment.sources {
        let is_mountain = flow.objects().any(|(id, state)| {
            id == offer.source
                && state
                    .representation
                    .card_like()
                    .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                    == Some(mountain)
        });
        if is_mountain
            && !sources
                .iter()
                .any(|source: &vizier_magic_wire::ManaAbilityActivation| {
                    source.source == offer.source
                })
        {
            sources.push(*offer);
            if sources.len() == 3 {
                break;
            }
        }
    }
    assert_eq!(sources.len(), 3, "three distinct red mana sources offered");
    let paid_sources = sources
        .iter()
        .map(|source| source.source)
        .collect::<Vec<_>>();
    let command = MagicCommand::ChoosePayment {
        decision_id: payment.id,
        decision_revision: payment.expected_revision,
        // Three Mountains supply {R} plus two mana for X.
        choice: ManaPaymentChoice::Pay(PaymentSelection {
            sources,
            ..PaymentSelection::default()
        }),
    };
    let mut id = payer.pending_command_id().unwrap().0;
    let out = issued(&mut payer, &mut id, A, &command);
    assert!(
        matches!(out, MagicOutcome::Committed(_)),
        "payment: {out:?}"
    );
    let flow = payer.state().active_flow_context().unwrap();
    for source in paid_sources {
        let state = flow.objects().find(|(id, _)| *id == source).unwrap().1;
        assert!(matches!(&state.role, ObjectRole::Permanent(permanent) if permanent.tapped));
    }
    *game = payer;
}

fn decline(game: &mut MagicEngine) {
    let payment = game.pending_payment().expect("optional payment");
    assert_eq!(payment.player, A);
    assert_eq!(payment.authority, A);
    assert!(payment.cancelable);
    let mut id = game.pending_command_id().unwrap().0;
    let command = MagicCommand::ChoosePayment {
        decision_id: payment.id,
        decision_revision: payment.expected_revision,
        choice: ManaPaymentChoice::Cancel,
    };
    assert!(matches!(
        issued(game, &mut id, A, &command),
        MagicOutcome::Committed(_)
    ));
    assert!(token_ids(game, A).is_empty());
}

fn finish_combat_to_end_step(game: &mut MagicEngine, id: &mut u64) {
    advance(game, id, StepKind::DeclareBlockers);
    assert!(matches!(
        issued(
            game,
            id,
            B,
            &MagicCommand::DeclareBlockers { blocks: Vec::new() }
        ),
        MagicOutcome::Committed(_)
    ));
    advance(game, id, StepKind::End);
}

#[test]
fn printed_summoner_created_set_and_blessing_survive_recipient_roots() {
    for blessing in [false, true] {
        let mut game = fixture(blessing);
        let mut id = 1;
        advance(&mut game, &mut id, StepKind::DeclareAttackers);
        assert_eq!(
            token_ids(&game, B).len(),
            2,
            "opponent Servo tokens are an unrelated set"
        );
        views(&game, "before attack");
        for viewer in [A, B] {
            let mut branch = root(&game, viewer).expect("pre-attack root");
            let mut branch_id = 1000 + u64::from(viewer.0) * 100;
            attack(&mut branch, &mut branch_id);
            views(&branch, "attack trigger");
            resolve_to_payment(&mut branch, &mut branch_id);
            views(&branch, "optional payment");
            let mut no_payment = root(&branch, A).expect("chooser root");
            decline(&mut no_payment);
            views(&no_payment, "declined payment");
            let mut declined_id = 2500;
            finish_combat_to_end_step(&mut no_payment, &mut declined_id);
            assert!(token_ids(&no_payment, A).is_empty());
            assert_eq!(token_ids(&no_payment, B).len(), 2);
            views(&no_payment, "declined end step");
            let mut paid = root(&branch, A).expect("chooser root");
            choose_x_and_pay(&mut paid);
            assert_created(&paid);
            views(&paid, "created set and delayed trigger");
            for delayed_viewer in [A, B] {
                let mut continuation = root(&paid, delayed_viewer).expect("delayed-trigger root");
                assert_created(&continuation);
                let captured = token_ids(&continuation, A);
                let mut next = 3000 + u64::from(delayed_viewer.0) * 100;
                finish_combat_to_end_step(&mut continuation, &mut next);
                views(&continuation, "end-step trigger");
                for end_viewer in [A, B] {
                    let mut end = root(&continuation, end_viewer).expect("end-step root");
                    let before = token_ids(&end, A);
                    let unrelated = token_ids(&end, B);
                    assert_eq!(unrelated.len(), 2);
                    assert_eq!(before.len(), captured.len());
                    let mut end_id = 5000 + u64::from(end_viewer.0) * 100;
                    for _ in 0..2 {
                        assert!(matches!(
                            pass(&mut end, &mut end_id),
                            MagicOutcome::Committed(_)
                        ));
                    }
                    let after = token_ids(&end, A);
                    if blessing {
                        assert_eq!(after, before);
                    } else {
                        assert!(after.is_empty());
                    }
                    assert_eq!(
                        token_ids(&end, B),
                        unrelated,
                        "unrelated Servo tokens survive"
                    );
                    object_in(&end, None, ZoneKind::Battlefield, SUMMONER);
                    views(&end, "resolved delayed trigger");
                }
            }
        }
    }
}
