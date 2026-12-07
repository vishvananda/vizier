use super::*;
use crate::game::evaluator::RuntimeQueries;
use crate::game::test_support::{self, Driver};
use crate::state::{
    Color, ManaRequirement, ModeId, ObjectReference, ObjectRole, StackChoices, ZoneKind,
};
use crate::{MagicCommand, ManaPaymentChoice, PaymentSelection};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const SUBJECT: &str = "00000000-0000-4000-8000-000000007119";
const FODDER: &str = "00000000-0000-4000-8000-000000007120";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000007119","name":"Generic Emerge Subject","layout":"normal","mana_cost":"{9}","type_line":"Creature","oracle_text":"Emerge {3}","power":"2","toughness":"2","keywords":["Emerge"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000007120","name":"Generic Emerge Payment","layout":"normal","mana_cost":"{3}","type_line":"Creature","oracle_text":"","power":"1","toughness":"4"}"#
);

pub(crate) fn sacrifice_reduces_generic_only_and_payment_history_survives_checkpoint() {
    let source = format!("{}\n{CARDS}", test_support::CARDS);
    let (mut engine, _, _, objects, _) = test_support::setup_battlefield(
        MatchId(*b"emerge-runtime01"),
        &source,
        &[SUBJECT, FODDER],
        &[],
    );
    let subject = objects[0];
    let fodder = objects[1];
    assert!(
        crate::state::validate_stack_choices(&StackChoices {
            emerged: true.into(),
            evoked: true,
            ..Default::default()
        })
        .is_err()
    );
    let elected = StackChoices {
        emerged: true.into(),
        ordered_objects: vec![ObjectReference::Live(fodder)],
        ..Default::default()
    };
    for generic in [2, 5] {
        let mut cost = vec![
            ManaRequirement::Generic(generic.into()),
            ManaRequirement::Colored(Color::White, 1.into()),
        ];
        let change = reduction(&engine, InFlightSubject::Cast(subject), &elected, &mut cost)
            .unwrap()
            .into_iter()
            .next()
            .unwrap();
        assert_eq!(change.amount.get(), generic.min(3));
        assert!(cost.contains(&ManaRequirement::Colored(Color::White, 1.into())));
        assert_eq!(
            cost.iter()
                .filter_map(|part| match part {
                    ManaRequirement::Generic(amount) => Some(amount.get()),
                    _ => None,
                })
                .sum::<i64>(),
            (generic - 3).max(0)
        );
    }
    test_support::move_to_zone(
        &mut engine,
        subject,
        ZoneKind::Hand,
        Some(A),
        ObjectRole::ZoneCard,
        999,
    );
    let subject = test_support::object_in(&engine, Some(A), ZoneKind::Hand, SUBJECT);
    let mut driver = Driver::new();
    let meta = driver.meta(&engine, A);
    let MagicOutcome::SuspendedModes(modes) =
        engine.submit(meta, MagicCommand::CastSpell { object: subject })
    else {
        panic!("emerge election");
    };
    driver.checkpoint(&engine);
    let MagicOutcome::SuspendedPayment(payment) = driver.submit(
        &mut engine,
        A,
        modes.choose_modes(vec![ModeId(2)]).unwrap(),
        String::new(),
    ) else {
        panic!("emerge sacrifice decision");
    };
    assert!(payment.sacrifices.contains(&fodder));
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        A,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                sacrifices: vec![fodder],
                ..Default::default()
            }),
        },
    );
    let stack = engine.objects_in(engine.location(ZoneKind::Stack, None));
    let [spell] = stack else {
        panic!("one spell");
    };
    let ObjectRole::Spell(state) = &engine.state.active_object(*spell).unwrap().role else {
        panic!("spell state");
    };
    assert!(state.choices.emerged.is_paid());
    assert_eq!(
        engine
            .rules_query()
            .object_reference_mana_value(&ObjectReference::Live(*spell))
            .unwrap()
            .get(),
        9
    );
    assert!(matches!(
        state.choices.ordered_objects.as_slice(),
        [ObjectReference::LastKnown(_)]
    ));
    assert_eq!(
        engine
            .rules_query()
            .emerge_sacrifice_toughness(&ObjectReference::Live(*spell), 1),
        Some(4)
    );
    assert_eq!(
        engine
            .rules_query()
            .emerge_sacrifice_toughness(&ObjectReference::Live(subject), 1),
        None
    );
    driver.checkpoint(&engine);
    driver.pass_window(&mut engine);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .filter(|object| engine.card_definition(**object) == engine.pack.id_for_oracle(SUBJECT))
            .count(),
        1
    );
}
