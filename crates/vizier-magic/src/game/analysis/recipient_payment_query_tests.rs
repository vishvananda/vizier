use super::*;
use crate::PaymentPart;
use crate::game::analysis::recipient_payment_prefix_tests::Fixture;
use crate::state::Representation;
use vizier_content_magic::FaceDefId;

fn invalidate_face(engine: &mut MagicEngine, source: ObjectId) {
    let Representation::CardLike(card) = &mut engine
        .state
        .objects_mut()
        .get_mut(source)
        .expect("source")
        .representation
    else {
        panic!("card");
    };
    card.face.face = FaceDefId::from_index(u32::MAX);
}

fn staged_fixture() -> (MagicEngine, ObjectId) {
    let mut fixture = Fixture::new(&["Howling Mine"], &["Forest", "Forest"]);
    fixture.cast("Howling Mine");
    let activation = fixture.engine.available_mana_abilities(PlayerId(1))[0];
    assert!(
        fixture
            .engine
            .stage_payment(PaymentPart::Source(activation))
            .is_ok(),
        "stage known source"
    );
    (fixture.engine, activation.source)
}

#[test]
fn cost_query_failure_is_not_a_proof_of_unaffordability() {
    let (mut engine, source) = staged_fixture();
    invalidate_face(&mut engine, source);
    let position = PaymentPosition::from_engine(engine);
    let before = position.engine().serialization_record();
    assert!(matches!(
        plan_position_with(
            &position,
            PaymentPlanningLimits {
                outcome_scope: PaymentOutcomeScope::CostBoundary,
                ..PaymentPlanningLimits::default()
            },
            |_, _, _| {},
        ),
        Err(SimulationError::RulesFault(
            crate::EngineFault::Characteristics
        )),
    ));
    assert_eq!(position.engine().serialization_record(), before);
}

#[test]
fn manual_cost_quote_preserves_production_query_failure() {
    let (mut engine, source) = staged_fixture();
    invalidate_face(&mut engine, source);
    let before = engine.serialization_record();
    assert!(matches!(
        engine.preview_payment_costs(),
        Err(SimulationError::RulesFault(
            crate::EngineFault::Characteristics
        )),
    ));
    assert_eq!(engine.serialization_record(), before);
}

#[test]
fn complete_native_cost_queries_still_admit_whole_payment() {
    let (engine, _) = staged_fixture();
    let position = PaymentPosition::from_engine(engine);
    let before = position.engine().serialization_record();
    let report = plan_position_with(
        &position,
        PaymentPlanningLimits {
            outcome_scope: PaymentOutcomeScope::CostBoundary,
            ..PaymentPlanningLimits::default()
        },
        |_, _, _| {},
    )
    .expect("exact cost plan");
    assert!(report.plan.is_some());
    assert!(!report.truncated);
    assert_eq!(position.engine().serialization_record(), before);
}
