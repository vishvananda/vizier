use super::*;
use crate::game::in_flight::InFlightSubject;
use crate::game::test_support::{Driver, object_in};
use crate::state::{ObjectReference, StackChoices};
use vizier_core::MatchId;

const SPELL: &str = "00000000-0000-4000-8000-000000008111";
const LAND: &str = "00000000-0000-4000-8000-000000008112";
const PLAIN: &str = "00000000-0000-4000-8000-000000008113";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000008111","name":"Generic Retrace","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"You gain 1 life.\nRetrace"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000008112","name":"Generic Land","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000008113","name":"Generic Plain Spell","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"You gain 1 life."}"#,
);

fn fixture() -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let setup = crate::PuzzleSetup {
        life: [20, 20],
        cards: [
            (SPELL, ZoneKind::Graveyard, PlayerId(1)),
            (PLAIN, ZoneKind::Graveyard, PlayerId(1)),
            (LAND, ZoneKind::Hand, PlayerId(1)),
            (PLAIN, ZoneKind::Hand, PlayerId(1)),
            (LAND, ZoneKind::Hand, PlayerId(2)),
        ]
        .map(|(oracle, zone, owner)| crate::PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .into(),
    };
    MagicEngine::new_puzzle(MatchId([81; 16]), [81; 32], pack, &setup).unwrap()
}

pub(crate) fn retrace_cost_only_accepts_one_live_owned_land_in_hand() {
    let engine = fixture();
    let player = PlayerId(1);
    let spell = object_in(&engine, Some(player), ZoneKind::Graveyard, SPELL);
    let land = object_in(&engine, Some(player), ZoneKind::Hand, LAND);
    let foreign = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, LAND);
    let nonland = object_in(&engine, Some(player), ZoneKind::Hand, PLAIN);
    let plain = object_in(&engine, Some(player), ZoneKind::Graveyard, PLAIN);
    assert!(can_cast(&engine, spell, player));
    assert!(!can_cast(&engine, spell, PlayerId(2)));
    assert!(!can_cast(&engine, plain, player));
    let subject = InFlightSubject::Cast(spell);
    assert!(engine.subject_requires_cost_choice(subject));
    assert_eq!(
        engine.pending_additional_cost_objects(player, subject, &StackChoices::default()),
        vec![land]
    );
    for objects in [
        vec![],
        vec![nonland],
        vec![foreign],
        vec![spell],
        vec![land, land],
    ] {
        let choices = StackChoices {
            ordered_objects: objects.into_iter().map(ObjectReference::Live).collect(),
            ..Default::default()
        };
        assert!(!engine.additional_costs_satisfied(player, subject, &choices));
    }
    let choices = StackChoices {
        ordered_objects: vec![ObjectReference::Live(land)],
        ..Default::default()
    };
    assert!(engine.additional_costs_satisfied(player, subject, &choices));
}

pub(crate) fn retrace_payment_checkpoint_replay_and_both_recipient_roots() {
    let mut engine = fixture();
    let initial = engine.state.clone();
    let player = PlayerId(1);
    let spell = object_in(&engine, Some(player), ZoneKind::Graveyard, SPELL);
    let land = object_in(&engine, Some(player), ZoneKind::Hand, LAND);
    let mut driver = Driver::new();
    assert_recipient_roots(&engine, "initial");
    let outcome = driver.submit(
        &mut engine,
        player,
        crate::MagicCommand::CastSpell { object: spell },
        String::new(),
    );
    let crate::MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("{outcome:?}")
    };
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine, "payment");
    let plain = object_in(&engine, Some(player), ZoneKind::Graveyard, PLAIN);
    for subject in [
        InFlightSubject::Cast(plain),
        InFlightSubject::CastBack(spell),
    ] {
        let mut denied = engine.clone();
        let cursor = denied.in_flight.as_mut().unwrap();
        cursor.subject = subject;
        cursor.refresh_hash();
        assert_eq!(
            denied.validate_in_flight(),
            Err(crate::EngineFault::InvalidInFlightCast)
        );
    }
    driver.commit(
        &mut engine,
        player,
        crate::MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::Pay(crate::PaymentSelection {
                sacrifices: vec![land],
                ..Default::default()
            }),
        },
    );
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine, "paid");
    assert_paid_land_disclosure(&engine, land);
    driver.resolve(&mut engine);
    assert_recipient_roots(&engine, "resolved");
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(player)))
            .len(),
        3
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).unwrap(),
        engine.state
    );
}

fn assert_recipient_roots(engine: &MagicEngine, stage: &str) {
    use crate::game::test_support::recipient_truth;
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let rebuilt = crate::MagicEngine::from_semantic_graph(
            MatchId([82; 16]),
            [82; 32],
            engine.pack.clone(),
            &graph,
            &recipient_truth(engine, &graph),
        );
        if stage == "payment" && viewer != PlayerId(1) {
            // Opponents receive a pending marker, never the private cost cursor.
            assert!(graph.pending_payment.is_none());
            assert!(matches!(
                rebuilt,
                Err(crate::SimulationError::IncompleteKnowledge)
            ));
        } else {
            let root = rebuilt.unwrap_or_else(|error| panic!("{stage} {viewer:?}: {error:?}"));
            assert_eq!(
                root.semantic_reference_graph(viewer)
                    .unwrap_or_else(|error| panic!("re-export {stage} {viewer:?}: {error:?}")),
                graph
            );
        }
    }
}

fn assert_paid_land_disclosure(engine: &MagicEngine, land: ObjectId) {
    use crate::state::{CastMethod, ObjectRole};
    let retained = engine.state.last_known.latest_for(land).unwrap();
    assert!(engine.public_graveyard_cast_discard_snapshot(retained));
    let row = engine
        .state
        .active_object(engine.stack_objects()[0])
        .unwrap()
        .clone();
    let ObjectRole::Spell(spell) = &row.role else {
        panic!("spell");
    };
    assert!(
        crate::game::graveyard_cast_discard_recipient::public_selection(
            engine,
            &row,
            &spell.choices
        )
    );
    for modification in 0..4 {
        let mut changed = row.clone();
        let ObjectRole::Spell(spell) = &mut changed.role else {
            panic!("spell");
        };
        match modification {
            0 => spell.cast_via = CastMethod::Normal,
            1 => spell.cast_from = engine.location(ZoneKind::Hand, Some(spell.controller)),
            2 => spell.cost.calculation_order.clear(),
            3 => spell
                .choices
                .ordered_objects
                .push(ObjectReference::LastKnown(retained)),
            _ => unreachable!(),
        }
        let selected = spell.choices.clone();
        assert!(
            !crate::game::graveyard_cast_discard_recipient::public_selection(
                engine, &changed, &selected
            )
        );
    }
    let mut changed = engine.clone();
    std::sync::Arc::make_mut(&mut changed.state.last_known).edit(retained, |snapshot| {
        snapshot.characteristics.type_line.card_types.clear();
    });
    assert!(!changed.public_graveyard_cast_discard_snapshot(retained));
}

#[test]
fn retrace_rejects_departed_land_and_spell_incarnations() {
    use crate::game::tests::instance_isolation::move_card;
    let mut engine = fixture();
    let player = PlayerId(1);
    let spell = object_in(&engine, Some(player), ZoneKind::Graveyard, SPELL);
    let land = object_in(&engine, Some(player), ZoneKind::Hand, LAND);
    let selected = StackChoices {
        ordered_objects: vec![ObjectReference::Live(land)],
        ..Default::default()
    };
    assert!(engine.additional_costs_satisfied(player, InFlightSubject::Cast(spell), &selected));
    let departed = move_card(&mut engine, land, ZoneKind::Graveyard);
    let returned = move_card(&mut engine, departed, ZoneKind::Hand);
    assert_ne!(land, returned);
    assert!(!engine.additional_costs_satisfied(player, InFlightSubject::Cast(spell), &selected));
    let current = StackChoices {
        ordered_objects: vec![ObjectReference::Live(returned)],
        ..Default::default()
    };
    assert!(engine.additional_costs_satisfied(player, InFlightSubject::Cast(spell), &current));
    let departed_spell = move_card(&mut engine, spell, ZoneKind::Hand);
    let returned_spell = move_card(&mut engine, departed_spell, ZoneKind::Graveyard);
    assert!(!can_cast(&engine, spell, player));
    assert!(can_cast(&engine, returned_spell, player));
}
