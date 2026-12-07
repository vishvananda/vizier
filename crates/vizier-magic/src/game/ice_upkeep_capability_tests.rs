use super::*;

const MUDSLIDE: &str = "00000000-0000-4000-8000-000000000066";
const FLYING_CREATURE: &str = "00000000-0000-4000-8000-000000000067";

pub(super) fn assert_mudslide_excludes_flying_creatures_from_untap_and_payment_selection() {
    let cards = super::upkeep_trigger::upkeep_cards();
    let (mut engine, _, mut driver, _, second) = super::setup_battlefield(
        MatchId(*b"mudslide-capabil"),
        &cards,
        &[MUDSLIDE],
        &[BEARS, BEARS, FLYING_CREATURE, FOREST, FOREST],
    );
    let (ground, second_ground, flyer) = (second[0], second[1], second[2]);
    for object in [ground, second_ground, flyer] {
        let ObjectRole::Permanent(permanent) = &mut engine
            .state
            .objects_mut()
            .get_mut(object)
            .expect("creature")
            .role
        else {
            panic!("creature permanent")
        };
        permanent.tapped = true;
    }
    engine.initial_state = crate::game::share_state(engine.state.clone());

    driver.finish_turn(&mut engine);
    assert!(matches!(
        &engine.state.objects().get(ground).expect("ground").role,
        ObjectRole::Permanent(permanent) if permanent.tapped
    ));
    assert!(matches!(
        &engine
            .state
            .objects()
            .get(second_ground)
            .expect("second ground")
            .role,
        ObjectRole::Permanent(permanent) if permanent.tapped
    ));
    assert!(matches!(
        &engine.state.objects().get(flyer).expect("flyer").role,
        ObjectRole::Permanent(permanent) if !permanent.tapped
    ));

    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("upkeep priority")
    };
    driver.commit(&mut engine, holder, MagicCommand::PassPriority);
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("second upkeep priority")
    };
    let outcome = driver.submit(
        &mut engine,
        holder,
        MagicCommand::PassPriority,
        "resolve Mudslide selection".to_owned(),
    );
    let MagicOutcome::SuspendedObjectChoice(selection) = outcome else {
        panic!("Mudslide selection: {outcome:?}")
    };
    assert_eq!(selection.candidates, [ground, second_ground]);
    assert!(!selection.candidates.contains(&flyer));

    let outcome = engine.submit(
        driver.meta(&engine, PlayerId(2)),
        selection.choose(ground).expect("choose ground creature"),
    );
    let MagicOutcome::SuspendedObjectChoice(selection) = outcome else {
        panic!("continued Mudslide selection: {outcome:?}")
    };
    assert_eq!(selection.candidates, [second_ground]);
    let MagicOutcome::SuspendedPayment(payment) =
        engine.submit(driver.meta(&engine, PlayerId(2)), selection.cancel())
    else {
        panic!("Mudslide payment")
    };
    assert!(
        second[3..]
            .iter()
            .all(|forest| { payment.sources.iter().any(|offer| offer.source == *forest) })
    );
    let outcome = engine.submit(
        driver.meta(&engine, PlayerId(2)),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::auto_pay(),
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(matches!(
        &engine.state.objects().get(ground).expect("ground").role,
        ObjectRole::Permanent(permanent) if !permanent.tapped
    ));
    assert!(matches!(
        &engine
            .state
            .objects()
            .get(second_ground)
            .expect("second ground")
            .role,
        ObjectRole::Permanent(permanent) if permanent.tapped
    ));
}
