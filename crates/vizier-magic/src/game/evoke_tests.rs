use super::{
    MagicCommand, MagicEngine, MagicOutcome,
    test_support::{Driver, object_in},
};
use crate::state::MagicCost as _;
use crate::{
    CardPack,
    state::{CastMethod, ModeId, ObjectRole, ZoneKind},
};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SUBJECT: &str = "00000000-0000-4000-8000-000000007274";
pub(super) const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000007274","name":"Generic Evoke Subject","layout":"normal","mana_cost":"{0}","type_line":"Creature — Elemental","oracle_text":"Flash\nEvoke {0}","power":"2","toughness":"2","keywords":["Flash","Evoke"]}"#;

#[test]
fn payment_election_survives_checkpoint_and_only_evoke_triggers_sacrifice() {
    super::web_slinging::tests::elected_and_ordinary_casts_retain_payment_and_entry_condition_through_roots_and_replay();
    super::surge::tests::friendly_casts_unlock_cost_but_opponents_and_previous_turn_do_not();
    super::surge::tests::elected_and_ordinary_casts_retain_provenance_through_roots_and_replay();
    super::surge::tests::surge_in_hand_is_cast_only_not_an_activated_action();
    super::emerge::tests::sacrifice_reduces_generic_only_and_payment_history_survives_checkpoint();
    super::offspring_tests::paid_and_unpaid_entry_copy_preserves_abilities_and_base_stats();
    for evoked in [false, true] {
        let pack = CardPack::from_json_lines(SOURCE).unwrap();
        let card = pack.id_for_oracle(SUBJECT).unwrap();
        let mut engine = MagicEngine::new_with_opening_hands(
            MatchId(*b"evoke-runtime-01"),
            [19; 32],
            pack,
            [(A, vec![card; 12]), (B, vec![card; 12])],
            7,
        )
        .unwrap();
        let mut driver = Driver::new();
        let object = object_in(&engine, Some(A), ZoneKind::Hand, SUBJECT);
        let meta = driver.meta(&engine, A);
        let MagicOutcome::SuspendedModes(decision) =
            engine.submit(meta, MagicCommand::CastSpell { object })
        else {
            panic!("evoke payment election");
        };
        driver.checkpoint(&engine);
        driver.commit(
            &mut engine,
            A,
            decision
                .choose_modes(vec![ModeId(if evoked { 2 } else { 1 })])
                .unwrap(),
        );
        let stack = engine.objects_in(engine.location(ZoneKind::Stack, None));
        assert_eq!(stack.len(), 1);
        let ObjectRole::Spell(spell) = &engine.state.active_object(stack[0]).unwrap().role else {
            panic!("spell");
        };
        assert_eq!(spell.choices.evoked, evoked);
        assert_eq!(
            spell.cast_via,
            if evoked {
                CastMethod::Alternative(super::evoke::EVOKE_CAST)
            } else {
                CastMethod::Normal
            }
        );
        driver.checkpoint(&engine);
        driver.pass_window(&mut engine);
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .len(),
            1
        );
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Stack, None))
                .len(),
            usize::from(evoked)
        );
        if evoked {
            driver.pass_window(&mut engine);
            assert!(
                engine
                    .objects_in(engine.location(ZoneKind::Battlefield, None))
                    .is_empty()
            );
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Graveyard, Some(A)))
                    .len(),
                1
            );
        }
    }
}

#[test]
fn nonmana_evoke_exiles_another_matching_card_before_entering() {
    let subject_source = SOURCE
        .replace("Evoke {0}", "Evoke—Exile a green card from your hand.")
        .replace("\"keywords\"", "\"colors\":[\"G\"],\"keywords\"");
    let fodder = r#"{"oracle_id":"00000000-0000-4000-8000-000000007276","name":"Generic Green Payment","layout":"normal","mana_cost":"{G}","type_line":"Creature","power":"1","toughness":"1","oracle_text":""}"#;
    let pack = CardPack::from_json_lines(&format!("{subject_source}\n{fodder}")).unwrap();
    let subject = pack.id_for_oracle(SUBJECT).unwrap();
    let payment = pack
        .id_for_oracle("00000000-0000-4000-8000-000000007276")
        .unwrap();
    let cards = vec![subject, subject, payment, payment];
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"evoke-runtime-02"),
        [21; 32],
        pack,
        [(A, cards.clone()), (B, cards)],
        4,
    )
    .unwrap();
    let mut driver = Driver::new();
    let object = object_in(&engine, Some(A), ZoneKind::Hand, SUBJECT);
    let fodder = object_in(
        &engine,
        Some(A),
        ZoneKind::Hand,
        "00000000-0000-4000-8000-000000007276",
    );
    let MagicOutcome::SuspendedModes(modes) = driver.submit(
        &mut engine,
        A,
        MagicCommand::CastSpell { object },
        String::new(),
    ) else {
        panic!("cost election");
    };
    let MagicOutcome::SuspendedPayment(payment) = driver.submit(
        &mut engine,
        A,
        modes.choose_modes(vec![ModeId(2)]).unwrap(),
        String::new(),
    ) else {
        panic!("nonmana payment");
    };
    assert!(payment.sacrifices.contains(&fodder));
    assert!(!payment.sacrifices.contains(&object));
    let invalid = MagicCommand::ChoosePayment {
        decision_id: payment.id,
        decision_revision: payment.expected_revision,
        choice: super::ManaPaymentChoice::Pay(super::PaymentSelection {
            sacrifices: vec![object],
            ..super::PaymentSelection::default()
        }),
    };
    let before = engine.state().canonical_hash();
    let cursor_before = engine.in_flight.clone();
    assert_eq!(
        driver.submit(&mut engine, A, invalid, String::new()),
        MagicOutcome::Rejected(super::CommandRejection::CannotPay)
    );
    assert_eq!(engine.state().canonical_hash(), before);
    assert_eq!(engine.in_flight, cursor_before);
    // The unified payment is atomic. Checkpoint the live offer before
    // selecting the complete nonmana payment; no partial sacrifice is staged.
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        A,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: super::ManaPaymentChoice::Pay(super::PaymentSelection {
                sacrifices: vec![fodder],
                ..super::PaymentSelection::default()
            }),
        },
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        1
    );
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .is_empty()
    );
    for viewer in [A, B] {
        engine
            .semantic_reference_graph(viewer)
            .expect("public paid evoke cost");
    }
    let spell = engine.stack_objects()[0];
    let ObjectRole::Spell(announced) = &engine.state.active_object(spell).unwrap().role else {
        panic!("evoke spell")
    };
    let [crate::state::ObjectReference::LastKnown(retained)] =
        announced.choices.ordered_objects.as_slice()
    else {
        panic!("paid exile snapshot")
    };
    let retained = *retained;
    assert!(engine.public_hand_exile_cost_snapshot(retained));
    let mut denied = engine.clone();
    let ObjectRole::Spell(announced) = &mut denied.state.objects_mut().get_mut(spell).unwrap().role
    else {
        panic!("evoke spell")
    };
    announced.cost = crate::state::LockedCost::spell(vec![], 0);
    assert!(!denied.public_hand_exile_cost_snapshot(retained));
    assert!(denied.recipient_retained_state(B, retained).is_none());
    driver.pass_window(&mut engine);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .len(),
        1
    );
    driver.pass_window(&mut engine);
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .is_empty()
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(A)))
            .len(),
        1
    );
    assert!(engine.public_hand_exile_cost_snapshot(retained));
    for viewer in [A, B] {
        engine
            .semantic_reference_graph(viewer)
            .expect("retained public paid evoke cost");
    }
}
