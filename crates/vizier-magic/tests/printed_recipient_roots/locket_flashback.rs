//! Locket's count at the real flashback cost boundary, including recipient roots.
use crate::common::{
    issued, issued_payment, pass, region, submit, view_roundtrip_and_root, wire_pack,
};
use crate::knight::{object_in, resolve, root};
use vizier_core::{ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{CastMethod, ObjectRole, PhaseKind, RuleTag, ZoneKind};
use vizier_magic_wire::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PaymentSelection,
    PuzzleCard, PuzzleSetup,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const LOCKET: &str = "bfbfa8c1-5b03-40bb-8a4c-aedb768cb023";
const THINK: &str = "fa85c5a2-8e83-4624-a35a-a0bbf17ecbb4";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

fn fixture(other_copies: usize) -> MagicEngine {
    let pack = wire_pack(include_str!("locket-flashback-sources.jsonl"));
    let mut rows = vec![
        (LOCKET, A, ZoneKind::Battlefield),
        (THINK, A, ZoneKind::Graveyard),
        (THINK, B, ZoneKind::Graveyard),
        (ISLAND, A, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n(
        (THINK, A, ZoneKind::Graveyard),
        other_copies,
    ));
    rows.extend(std::iter::repeat_n(
        (FOREST, A, ZoneKind::Battlefield),
        2 - other_copies,
    ));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((FOREST, player, ZoneKind::Library), 6));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).expect("printed definition"),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([182; 16]),
        [182; 32],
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

fn paired(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "locket-flashback", stage);
    }
}

fn graveyard_thinks(game: &MagicEngine, player: PlayerId) -> Vec<ObjectId> {
    let definition = game.card_pack().id_for_oracle(THINK).unwrap();
    let flow = game.state().active_flow_context().unwrap();
    region(game, player, ZoneKind::Graveyard)
        .into_iter()
        .filter(|object| {
            flow.objects().any(|(id, state)| {
                id == *object
                    && state
                        .representation
                        .card_like()
                        .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                        == Some(definition)
            })
        })
        .collect()
}

fn run(mut game: MagicEngine, other_copies: usize, recipient: bool, id_start: u64) {
    let mut id = id_start;
    let before = graveyard_thinks(&game, A);
    assert_eq!(before.len(), other_copies + 1);
    assert_eq!(graveyard_thinks(&game, B).len(), 1);
    let spell = before[0];
    let hand_before = region(&game, A, ZoneKind::Hand).len();
    let island = object_in(&game, None, ZoneKind::Battlefield, ISLAND);
    let cast = MagicCommand::CastSpell { object: spell };
    let outcome = if recipient {
        issued(&mut game, &mut id, A, &cast)
    } else {
        submit(&mut game, &mut id, A, cast)
    };
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("flashback payment: {outcome:?}");
    };
    assert_eq!(payment.player, A);
    assert_eq!(payment.authority, A);
    assert_eq!(payment.sources.len(), 3 - other_copies);
    assert!(payment.sources.iter().any(|source| source.source == island));
    let identities: Vec<_> = payment.sources.iter().map(|source| source.source).collect();
    assert_eq!(
        identities
            .iter()
            .filter(|source| **source == island)
            .count(),
        1
    );
    for source in &identities {
        let flow = game.state().active_flow_context().unwrap();
        let state = flow.objects().find(|(id, _)| id == source).unwrap().1;
        let definition = state
            .representation
            .card_like()
            .unwrap()
            .card_definition()
            .unwrap();
        assert!(
            definition == game.card_pack().id_for_oracle(ISLAND).unwrap()
                || definition == game.card_pack().id_for_oracle(FOREST).unwrap()
        );
    }
    paired(&game, "payment");
    if recipient {
        // Resume from the acting recipient's decoded pending-payment root.
        let mut resumed = root(&game, A).expect("independent pending payment root");
        let pending = resumed.pending_payment().expect("restored payment");
        assert_eq!(pending.sources.len(), 3 - other_copies);
        let restored_sources: Vec<_> = pending.sources.iter().map(|source| source.source).collect();
        let mut resumed_id = resumed.pending_command_id().unwrap().0;
        issued_payment(&mut resumed, &pending, ClientCommandId(resumed_id));
        resumed_id += 1;
        for source in restored_sources {
            let flow = resumed.state().active_flow_context().unwrap();
            let state = flow.objects().find(|(id, _)| *id == source).unwrap().1;
            assert!(matches!(&state.role, ObjectRole::Permanent(permanent) if permanent.tapped));
        }
        assert_eq!(graveyard_thinks(&resumed, A).len(), other_copies);
        resolve(&mut resumed, &mut resumed_id);
        assert_eq!(region(&resumed, A, ZoneKind::Hand).len(), hand_before + 1);
        assert_eq!(graveyard_thinks(&resumed, A).len(), other_copies);
        object_in(&resumed, None, ZoneKind::Exile, THINK);
        paired(&resumed, "restored payment resolved and exiled");
    }

    // A strict subset of the exact offered sources cannot pay this cost.
    let mut underpaid = game.clone();
    let mut underpaid_id = underpaid.pending_command_id().unwrap().0;
    let outcome = submit(
        &mut underpaid,
        &mut underpaid_id,
        A,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                sources: payment.sources[..payment.sources.len() - 1].to_vec(),
                ..Default::default()
            }),
        },
    );
    assert!(
        matches!(outcome, MagicOutcome::Rejected(CommandRejection::CannotPay)),
        "one fewer source must fail: {outcome:?}"
    );

    id = game.pending_command_id().unwrap().0;
    if recipient {
        issued_payment(&mut game, &payment, ClientCommandId(id));
        id += 1;
    } else {
        let outcome = submit(
            &mut game,
            &mut id,
            A,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::Pay(PaymentSelection {
                    sources: payment.sources.clone(),
                    ..Default::default()
                }),
            },
        );
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "payment: {outcome:?}"
        );
    }
    for source in identities {
        let flow = game.state().active_flow_context().unwrap();
        let state = flow
            .objects()
            .find(|(object, _)| *object == source)
            .unwrap()
            .1;
        assert!(
            matches!(&state.role, ObjectRole::Permanent(permanent) if permanent.tapped),
            "the exact offered source was spent"
        );
    }
    let remaining = graveyard_thinks(&game, A);
    assert_eq!(remaining.len(), other_copies);
    assert!(
        remaining
            .iter()
            .all(|object| before.contains(object) && *object != spell)
    );
    assert_eq!(graveyard_thinks(&game, B).len(), 1);
    let stack = object_in(&game, None, ZoneKind::Stack, THINK);
    let flow = game.state().active_flow_context().unwrap();
    let state = flow
        .objects()
        .find(|(object, _)| *object == stack)
        .unwrap()
        .1;
    assert!(matches!(&state.role, ObjectRole::Spell(spell)
        if spell.cast_via == CastMethod::Alternative(RuleTag(70_234))));
    paired(&game, "flashback on stack");
    resolve(&mut game, &mut id);
    assert_eq!(region(&game, A, ZoneKind::Hand).len(), hand_before + 1);
    assert_eq!(graveyard_thinks(&game, A), remaining);
    assert_eq!(graveyard_thinks(&game, B).len(), 1);
    object_in(&game, None, ZoneKind::Exile, THINK);
    paired(&game, "resolved and exiled");
}

#[test]
fn printed_locket_flashback_counts_other_cards_in_native_and_recipient_roots() {
    for other_copies in 0..=2 {
        let original = fixture(other_copies);
        paired(&original, "initial");
        run(original.clone(), other_copies, false, 1000);
        for viewer in [A, B] {
            let branch = root(&original, viewer).expect("independent recipient root");
            run(branch, other_copies, true, 2000 + u64::from(viewer.0) * 100);
        }
    }
}
