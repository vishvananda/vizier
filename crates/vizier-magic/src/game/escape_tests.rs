use crate::game::in_flight::InFlightSubject;
use crate::game::test_support::{Driver, object_in};
use crate::state::{ObjectReference, StackChoices, ZoneKind};
use crate::{
    CardPack, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PaymentSelection,
};
use vizier_core::{MatchId, PlayerId};

pub(in crate::game) const SPELL: &str = "00000000-0000-4000-8000-000000007238";
pub(in crate::game) const FILLER: &str = "00000000-0000-4000-8000-000000007239";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000007238","name":"Checkpoint Escape","layout":"normal","mana_cost":"{7}","type_line":"Creature","oracle_text":"Escape—{0}, Exile one other card from your graveyard.","keywords":["Escape"],"power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000007239","name":"Ordinary Escape Filler","layout":"normal","type_line":"Artifact Creature — Construct","oracle_text":"","power":"1","toughness":"1"}"#,
);

pub(in crate::game) fn fixture() -> MagicEngine {
    fixture_with_escape_cost("one other card", 1)
}

fn fixture_with_escape_cost(cards_to_exile: &str, count: usize) -> MagicEngine {
    let pack = CardPack::from_json_lines(&CARDS.replace("one other card", cards_to_exile)).unwrap();
    let setup = crate::PuzzleSetup {
        life: [20, 20],
        cards: [(SPELL, PlayerId(1))]
            .into_iter()
            .chain(std::iter::repeat_n((FILLER, PlayerId(1)), count))
            .chain([(FILLER, PlayerId(2))])
            .map(|(oracle, owner)| crate::PuzzleCard {
                definition: pack.id_for_oracle(oracle).unwrap(),
                owner,
                zone: ZoneKind::Graveyard,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect(),
    };
    MagicEngine::new_puzzle(MatchId([138; 16]), [138; 32], pack, &setup).unwrap()
}

pub(crate) fn escape_cost_validation_excludes_self_foreign_duplicates_and_last_known() {
    let engine = fixture();
    let player = PlayerId(1);
    let spell = object_in(&engine, Some(player), ZoneKind::Graveyard, SPELL);
    let own = object_in(&engine, Some(player), ZoneKind::Graveyard, FILLER);
    let foreign = object_in(&engine, Some(PlayerId(2)), ZoneKind::Graveyard, FILLER);
    for no_object in [
        InFlightSubject::CombatDamage,
        InFlightSubject::CombatDamageAssignment,
        InFlightSubject::CombatDeclaration,
        InFlightSubject::TurnBoundary,
        InFlightSubject::OpeningHand,
    ] {
        assert!(!engine.subject_requires_cost_choice(no_object));
        assert!(
            engine
                .additional_costs_for_subject(no_object, &StackChoices::default())
                .is_none()
        );
    }
    let subject = InFlightSubject::Cast(spell);
    assert!(super::can_cast(&engine, spell, player));
    assert!(!super::can_cast(&engine, spell, PlayerId(2)));
    assert!(!super::can_cast(&engine, own, player));
    let candidates =
        engine.pending_additional_cost_objects(player, subject, &StackChoices::default());
    assert_eq!(candidates, vec![own]);
    for objects in [vec![], vec![spell], vec![foreign], vec![own, own]] {
        let choices = StackChoices {
            ordered_objects: objects.into_iter().map(ObjectReference::Live).collect(),
            ..Default::default()
        };
        assert!(!engine.additional_costs_satisfied(player, subject, &choices));
    }
    let stale = StackChoices {
        ordered_objects: vec![ObjectReference::LastKnown(
            crate::state::LastKnownId::from_index(u32::MAX),
        )],
        ..Default::default()
    };
    assert!(!engine.additional_costs_satisfied(player, subject, &stale));
    let choices = StackChoices {
        ordered_objects: vec![ObjectReference::Live(own)],
        ..Default::default()
    };
    assert!(engine.additional_costs_satisfied(player, subject, &choices));
}

pub(crate) fn escape_suspended_payment_checkpoint_and_replay_keep_cost_provenance() {
    let mut engine = fixture_with_escape_cost("three other cards", 3);
    let initial = engine.state.clone();
    let player = PlayerId(1);
    let spell = object_in(&engine, Some(player), ZoneKind::Graveyard, SPELL);
    let own = object_in(&engine, Some(player), ZoneKind::Graveyard, FILLER);
    let mut driver = Driver::new();
    let outcome = driver.submit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object: spell },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(pending) = outcome else {
        panic!("escape payment: {outcome:?}")
    };
    let selected = engine.plan_object_payment_for_fixture(&pending).unwrap();
    assert_eq!(selected.len(), 3);
    assert_eq!(selected, pending.sacrifices);
    driver.checkpoint(&engine);
    for subject in [InFlightSubject::Cast(own), InFlightSubject::CastBack(spell)] {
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
        MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                sacrifices: selected,
                ..Default::default()
            }),
        },
    );
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        3
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .len(),
        1
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(player)))
            .len(),
        0
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).unwrap(),
        engine.state
    );
}
