use super::*;
use crate::game::test_support::{Driver, object_in, recipient_truth};
use crate::state::{Color, ManaRequirement, ObjectRole};
use crate::{CardPack, MagicCommand, MagicOutcome, ManaPaymentChoice, PaymentSelection};
use vizier_core::MatchId;

const SPELL: &str = "00000000-0000-4000-8000-000000018001";
const HELPER: &str = "00000000-0000-4000-8000-000000018002";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000018001","name":"Generic Harmonize Spell","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"You gain 1 life.\nHarmonize {4}","keywords":["Harmonize"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000018002","name":"Generic Helper","layout":"normal","type_line":"Creature","power":"4","toughness":"4","oracle_text":""}"#,
);

fn fixture() -> MagicEngine {
    fixture_with_spells(1)
}

fn fixture_with_spells(count: usize) -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let cards = [
        (SPELL, ZoneKind::Graveyard, PlayerId(1)),
        (HELPER, ZoneKind::Battlefield, PlayerId(1)),
        (HELPER, ZoneKind::Battlefield, PlayerId(2)),
    ]
    .into_iter()
    .chain(std::iter::repeat_n(
        (SPELL, ZoneKind::Graveyard, PlayerId(1)),
        count - 1,
    ))
    .chain(std::iter::repeat_n(
        (HELPER, ZoneKind::Battlefield, PlayerId(1)),
        count - 1,
    ))
    .map(|(id, zone, owner)| crate::PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    MagicEngine::new_puzzle(
        MatchId([180; 16]),
        [180; 32],
        pack,
        &crate::PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

pub(crate) fn optional_helper_reduces_only_generic_and_refuses_extra_or_foreign_helpers() {
    let engine = fixture();
    let player = PlayerId(1);
    let spell = object_in(&engine, Some(player), ZoneKind::Graveyard, SPELL);
    let own = object_in(&engine, None, ZoneKind::Battlefield, HELPER);
    let foreign = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|id| engine.controller(*id) == Some(PlayerId(2)))
        .unwrap();
    let subject = InFlightSubject::Cast(spell);
    assert!(can_cast(&engine, spell, player));
    assert!(!can_cast(&engine, spell, PlayerId(2)));
    assert!(engine.additional_costs_satisfied(player, subject, &StackChoices::default()));
    assert_eq!(
        pending(&engine, player, subject, &StackChoices::default()),
        Some(vec![own])
    );
    for objects in [
        vec![foreign],
        vec![own, own],
        vec![own, foreign],
        vec![spell],
    ] {
        let choices = StackChoices {
            ordered_objects: objects.into_iter().map(ObjectReference::Live).collect(),
            ..Default::default()
        };
        assert!(!engine.additional_costs_satisfied(player, subject, &choices));
    }
    let choices = StackChoices {
        ordered_objects: vec![ObjectReference::Live(own)],
        ..Default::default()
    };
    assert!(engine.additional_costs_satisfied(player, subject, &choices));
    let mut requirements = vec![
        ManaRequirement::Generic(2_i64.into()),
        ManaRequirement::Colored(Color::Blue, 1_i64.into()),
    ];
    let adjustments = reduction(&engine, subject, &choices, &mut requirements).unwrap();
    assert_eq!(adjustments[0].amount, 2_i64.into());
    assert_eq!(
        requirements,
        vec![ManaRequirement::Colored(Color::Blue, 1_i64.into())]
    );
}

fn roots(engine: &MagicEngine, stage: &str) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let rebuilt = MagicEngine::from_semantic_graph(
            MatchId([181; 16]),
            [181; 32],
            engine.pack.clone(),
            &graph,
            &recipient_truth(engine, &graph),
        );
        if graph.pending && viewer == PlayerId(2) {
            assert!(graph.pending_payment.is_none());
            assert!(matches!(
                rebuilt,
                Err(crate::SimulationError::IncompleteKnowledge)
            ));
        } else {
            let rebuilt = rebuilt.unwrap_or_else(|e| panic!("{stage} {viewer:?}: {e:?}"));
            assert_eq!(
                rebuilt.semantic_reference_graph(viewer).unwrap(),
                graph,
                "{stage} {viewer:?}"
            );
        }
    }
}

pub(crate) fn payment_checkpoint_replay_and_both_recipient_roots() {
    let mut engine = fixture();
    let initial = engine.state.clone();
    let player = PlayerId(1);
    let spell = object_in(&engine, Some(player), ZoneKind::Graveyard, SPELL);
    let own = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|id| engine.controller(*id) == Some(player))
        .unwrap();
    let mut driver = Driver::new();
    roots(&engine, "initial");
    let outcome = driver.submit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object: spell },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("{outcome:?}");
    };
    driver.checkpoint(&engine);
    roots(&engine, "payment");
    driver.commit(
        &mut engine,
        player,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                sacrifices: vec![own],
                ..Default::default()
            }),
        },
    );
    driver.checkpoint(&engine);
    roots(&engine, "paid");
    assert!(
        matches!(&engine.state.active_object(own).unwrap().role,ObjectRole::Permanent(p) if p.tapped)
    );
    driver.resolve(&mut engine);
    roots(&engine, "resolved");
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        1
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).unwrap(),
        engine.state
    );
}

pub(crate) fn exile_replaces_every_stack_departure_but_not_normal_casts_or_copies() {
    use crate::state::{CastMethod, RegionPlacement, ZoneChangeRequest, ZoneDestination};
    let mut engine = fixture();
    let player = PlayerId(1);
    let object = object_in(&engine, Some(player), ZoneKind::Graveyard, SPELL);
    let helper = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|id| engine.controller(*id) == Some(player))
        .unwrap();
    let mut driver = Driver::new();
    let outcome = driver.submit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("{outcome:?}");
    };
    driver.commit(
        &mut engine,
        player,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                sacrifices: vec![helper],
                ..Default::default()
            }),
        },
    );
    let object = engine.stack_objects()[0];
    for (zone, owner) in [
        (ZoneKind::Hand, Some(player)),
        (ZoneKind::Library, Some(player)),
        (ZoneKind::Graveyard, Some(player)),
        (ZoneKind::Exile, None),
    ] {
        let request = ZoneChangeRequest::move_to(
            object,
            engine.state.active_game_id(),
            engine.location(zone, owner),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        );
        let replaced = super::super::aftermath::replace_stack_departures(
            &engine.state,
            &engine.pack,
            std::slice::from_ref(&request),
        );
        let ZoneDestination::Move { location, .. } = replaced[0].destination else {
            panic!("move");
        };
        assert_eq!(location, engine.location(ZoneKind::Exile, None));
        for method in [CastMethod::Copy, CastMethod::Normal] {
            let mut state = engine.state.clone();
            let ObjectRole::Spell(spell) = &mut state.objects_mut().get_mut(object).unwrap().role
            else {
                panic!("spell");
            };
            spell.cast_via = method;
            assert_eq!(
                super::super::aftermath::replace_stack_departures(
                    &state,
                    &engine.pack,
                    std::slice::from_ref(&request)
                ),
                vec![request.clone()]
            );
        }
    }
}

#[test]
fn concurrent_harmonize_casts_reject_stale_and_reused_helpers() {
    use crate::game::test_support::move_to_zone;
    let mut engine = fixture_with_spells(2);
    let player = PlayerId(1);
    let graveyard = engine.location(ZoneKind::Graveyard, Some(player));
    let spells = engine.objects_in(graveyard).to_vec();
    let old_helper = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| engine.controller(*object) == Some(player))
        .unwrap();
    let untouched_helper = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| engine.controller(*object) == Some(player) && *object != old_helper)
        .unwrap();
    let role = engine.state.active_object(old_helper).unwrap().role.clone();
    move_to_zone(
        &mut engine,
        old_helper,
        ZoneKind::Hand,
        Some(player),
        ObjectRole::ZoneCard,
        100,
    );
    let hand_helper = object_in(&engine, Some(player), ZoneKind::Hand, HELPER);
    move_to_zone(
        &mut engine,
        hand_helper,
        ZoneKind::Battlefield,
        None,
        role,
        101,
    );
    let helper = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| engine.controller(*object) == Some(player) && *object != untouched_helper)
        .unwrap();
    assert_ne!(helper, old_helper);
    let second_helper = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| engine.controller(*object) == Some(player) && *object != helper)
        .unwrap();
    let mut driver = Driver::new();
    roots(&engine, "two spells before casting");
    // The first cast taps the new incarnation. The second cannot reuse it;
    // tapping the other player's creature is also refused.
    for (index, spell) in spells.into_iter().enumerate() {
        let outcome = driver.submit(
            &mut engine,
            player,
            MagicCommand::CastSpell { object: spell },
            String::new(),
        );
        let MagicOutcome::SuspendedPayment(payment) = outcome else {
            panic!("{outcome:?}")
        };
        let pay = |helper| MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                sacrifices: vec![helper],
                ..Default::default()
            }),
        };
        let revision = engine.state.revision;
        assert!(matches!(
            driver.submit(&mut engine, player, pay(old_helper), String::new()),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(engine.state.revision, revision);
        if index == 1 {
            assert!(matches!(
                driver.submit(&mut engine, player, pay(helper), String::new()),
                MagicOutcome::Rejected(_)
            ));
            assert_eq!(engine.state.revision, revision);
            let foreign = engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .iter()
                .copied()
                .find(|object| engine.controller(*object) == Some(PlayerId(2)))
                .unwrap();
            assert!(matches!(
                driver.submit(&mut engine, player, pay(foreign), String::new()),
                MagicOutcome::Rejected(_)
            ));
            assert_eq!(engine.state.revision, revision);
        }
        driver.commit(
            &mut engine,
            player,
            pay(if index == 0 { helper } else { second_helper }),
        );
        driver.checkpoint(&engine);
        roots(&engine, "concurrent paid spell");
        assert_eq!(engine.stack_objects().len(), index + 1);
    }
    for remaining in [1, 0] {
        driver.resolve(&mut engine);
        assert_eq!(engine.stack_objects().len(), remaining);
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Exile, None))
                .len(),
            2 - remaining
        );
        roots(&engine, "independent exile");
    }
    assert!(engine.objects_in(graveyard).is_empty());
}
