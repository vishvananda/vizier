use super::*;
use crate::game::test_support::{
    Driver, assert_recipient_roots, engine_with_card_source_and_opening, object_in,
};
use crate::state::{ObjectRole, ZoneKind};
use crate::{MagicCommand, MagicOutcome, ManaPaymentChoice};
use vizier_core::{MatchId, PlayerId};

const TIMING_ID: &str = "00000000-0000-4000-8000-00000000f1a7";
const FLASH_TEXT: &str = "You may cast this spell as though it had flash if you pay {0} more to cast it.\nYou gain 1 life.";

fn timing_engine(type_line: &str, text: &str) -> (MagicEngine, Driver, ObjectId) {
    let cards = serde_json::json!({
        "oracle_id": TIMING_ID, "name": "Timing Quote", "layout": "normal",
        "type_line": type_line, "mana_cost": "{0}", "oracle_text": text,
    })
    .to_string();
    let mut engine = engine_with_card_source_and_opening(
        MatchId([54; 16]),
        &cards,
        &[TIMING_ID; 12],
        &[TIMING_ID; 12],
        6,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let object = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, TIMING_ID);
    (engine, driver, object)
}

#[test]
fn unchanged_timing_quotes_borrow_in_main_combat_and_absent_priority() {
    for (kind, text) in [
        ("Sorcery", "You gain 1 life."),
        ("Instant", FLASH_TEXT),
        ("Sorcery", FLASH_TEXT),
    ] {
        let (mut engine, mut driver, object) = timing_engine(kind, text);
        let subject = InFlightSubject::Cast(object);
        let mut choices = StackChoices::default();
        choices
            .variables
            .insert(crate::state::VariableId(0), 3.into());
        for quoted_subject in [subject, InFlightSubject::TurnBoundary] {
            let quoted = timing_choices(&engine, quoted_subject, &choices);
            assert!(matches!(quoted, Cow::Borrowed(_)));
            assert_eq!(quoted.as_ref(), &choices);
        }
        driver.pass_window(&mut engine);
        assert!(!engine.sorcery_timing(PlayerId(1)));
        let quoted = timing_choices(&engine, subject, &choices);
        if kind == "Sorcery" && text == FLASH_TEXT {
            assert!(matches!(quoted, Cow::Owned(_)));
            assert_eq!(quoted.replicate_payments().len(), 1);
            assert_eq!(quoted.variables, choices.variables);
            assert!(choices.replicate_payments().is_empty());
        } else {
            assert!(matches!(quoted, Cow::Borrowed(_)));
            assert_eq!(quoted.as_ref(), &choices);
        }
        driver.pass_window(&mut engine);
        assert!(engine.priority_holder().is_none());
        let quoted = timing_choices(&engine, subject, &choices);
        assert!(matches!(quoted, Cow::Borrowed(_)));
        assert_eq!(quoted.as_ref(), &choices);
    }
}

#[test]
fn required_flash_election_preserves_existing_counts_and_original_choices() {
    let (mut engine, mut driver, object) = timing_engine("Sorcery", FLASH_TEXT);
    driver.pass_window(&mut engine);
    assert!(!engine.sorcery_timing(PlayerId(1)));
    let subject = InFlightSubject::Cast(object);
    let mut choices = StackChoices::default();
    choices
        .variables
        .insert(crate::state::VariableId(0), 3.into());
    let quoted = timing_choices(&engine, subject, &choices);
    let ability = *quoted.replicate_payments().keys().next().unwrap();
    let mut expected = choices.clone();
    expected.extras_mut().replicate_payments.insert(ability, 1);
    assert_eq!(quoted.as_ref(), &expected);
    assert!(choices.replicate_payments().is_empty());
    for count in [0, 1, 2, u32::MAX] {
        choices
            .extras_mut()
            .replicate_payments
            .insert(ability, count);
        let quoted = timing_choices(&engine, subject, &choices);
        assert!(matches!(quoted, Cow::Borrowed(_)));
        assert_eq!(quoted.as_ref(), &choices);
        assert_eq!(
            engine
                .spell_payment_options_with_static_modifiers(subject, &choices)
                .is_some(),
            count == 1,
        );
    }
}

pub(crate) fn flash_election_is_single_atomic_and_retained_through_payment_and_roots() {
    const ID: &str = "00000000-0000-4000-8000-00000000f1a5";
    let cards = serde_json::json!({"oracle_id":ID,"name":"Generic Flash Election","layout":"normal","type_line":"Sorcery","mana_cost":"{0}","oracle_text":"You may cast this spell as though it had flash if you pay {0} more to cast it.\nYou gain 1 life."}).to_string();
    let mut engine =
        engine_with_card_source_and_opening(MatchId([52; 16]), &cards, &[ID; 12], &[ID; 12], 6);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let player = PlayerId(1);
    let object = object_in(&engine, Some(player), ZoneKind::Hand, ID);
    assert_recipient_roots(&engine);
    let result = driver.submit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(before) = result else {
        panic!("{result:?}");
    };
    let ability = before.replicate_available[0];
    let state_hash = engine.state().canonical_hash();
    assert_recipient_roots(&engine);
    let result = driver.submit(
        &mut engine,
        player,
        MagicCommand::ChoosePayment {
            decision_id: before.id,
            decision_revision: before.expected_revision,
            choice: ManaPaymentChoice::Replicate { ability },
        },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(after) = result else {
        panic!("{result:?}");
    };
    assert_eq!(
        engine.state().canonical_hash(),
        state_hash,
        "election spends nothing"
    );
    assert!(!after.replicate_available.contains(&ability));
    assert_ne!(before.expected_revision, after.expected_revision);
    assert_recipient_roots(&engine);
    driver.checkpoint(&engine);
    let subject = InFlightSubject::Cast(object);
    let mut forged = StackChoices::default();
    forged.extras_mut().replicate_payments.insert(ability, 2);
    assert!(
        engine
            .spell_payment_options_with_static_modifiers(subject, &forged)
            .is_none()
    );
    for revision in [before.expected_revision, after.expected_revision] {
        let mut refused = engine.clone();
        let result = refused.submit(
            driver.meta(&refused, player),
            MagicCommand::ChoosePayment {
                decision_id: after.id,
                decision_revision: revision,
                choice: if revision == before.expected_revision {
                    ManaPaymentChoice::auto_pay()
                } else {
                    ManaPaymentChoice::Replicate { ability }
                },
            },
        );
        assert!(
            matches!(result, MagicOutcome::Rejected(_)),
            "stale or repeated election: {result:?}"
        );
        assert_eq!(
            refused.state().canonical_hash(),
            engine.state().canonical_hash()
        );
        assert_eq!(refused.pending_payment(), engine.pending_payment());
    }
    driver.commit(
        &mut engine,
        player,
        MagicCommand::ChoosePayment {
            decision_id: after.id,
            decision_revision: after.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    );
    let top = *engine.stack_objects().last().unwrap();
    let ObjectRole::Spell(spell) = &engine.state().active_object(top).unwrap().role else {
        panic!("spell");
    };
    assert_eq!(spell.choices.replicate_payments().get(&ability), Some(&1));
    assert_recipient_roots(&engine);
    driver.checkpoint(&engine);
    // The second cast is a response: permission automatically elects the surcharge.
    let second = object_in(&engine, Some(player), ZoneKind::Hand, ID);
    driver.commit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object: second },
    );
    let top = *engine.stack_objects().last().unwrap();
    let ObjectRole::Spell(spell) = &engine.state().active_object(top).unwrap().role else {
        panic!("spell");
    };
    assert_eq!(spell.choices.replicate_payments().get(&ability), Some(&1));
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    driver.resolve(&mut engine);
    assert_eq!(engine.active_game().players[&player].life.get(), 22);
    assert_recipient_roots(&engine);
}

pub(crate) fn optional_flash_mana_is_added_to_announced_x_without_replacing_the_spell_cost() {
    const ID: &str = "00000000-0000-4000-8000-00000000f1a6";
    let cards = serde_json::json!({"oracle_id":ID,"name":"Generic Variable Flash Quote","layout":"normal","type_line":"Sorcery","mana_cost":"{X}{R}","oracle_text":"You may cast this spell as though it had flash if you pay {2}{U} more to cast it.\nGeneric Variable Flash Quote deals X damage to any target."}).to_string();
    let mut engine =
        engine_with_card_source_and_opening(MatchId([53; 16]), &cards, &[ID; 12], &[ID; 12], 6);
    Driver::new().enter_main(&mut engine);
    let object = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, ID);
    let subject = InFlightSubject::Cast(object);
    let face = crate::game::replicate::face(&engine, subject).unwrap();
    let ability = *face
        .abilities
        .iter()
        .find(|id| cost(&engine, subject, **id).is_some())
        .unwrap();
    let mut choices = StackChoices::default();
    choices
        .variables
        .insert(crate::state::VariableId(0), 3.into());
    let quote = |choices: &StackChoices| {
        engine
            .spell_payment_options_with_static_modifiers(subject, choices)
            .unwrap()[0]
            .0
            .clone()
    };
    let plain = quote(&choices);
    choices.extras_mut().replicate_payments.insert(ability, 1);
    let flash = quote(&choices);
    assert!(
        flash.starts_with(&plain),
        "the original X and red cost remain intact"
    );
    assert_eq!(
        &flash[plain.len()..],
        &[
            crate::state::ManaRequirement::Generic(2.into()),
            crate::state::ManaRequirement::Colored(crate::state::Color::Blue, 1.into()),
        ]
    );
    choices.extras_mut().replicate_payments.insert(ability, 2);
    assert!(
        engine
            .spell_payment_options_with_static_modifiers(subject, &choices)
            .is_none()
    );
}
