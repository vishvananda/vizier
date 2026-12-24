#[test]
fn step_condition_uses_the_boundary_player_and_then_the_captured_player() {
    use crate::game::evaluator::RuntimeValue;
    use crate::game::node_upkeep_player_tests::{A, AFFLICTION, B, setup};
    use crate::game::test_support::object_in;
    use crate::state::ZoneKind;
    use crate::state::{ObjectReference, TypedValue};
    let (engine, _) = setup(&[]);
    let source = object_in(&engine, None, ZoneKind::Battlefield, AFFLICTION);
    let definition = engine.pack.id_for_oracle(AFFLICTION).unwrap();
    let ability_id = engine.pack.default_face(definition).unwrap().abilities[0];
    let ability = engine.pack.catalog().ability(ability_id).unwrap();
    let trigger = ability.trigger.as_ref().unwrap();
    let program = engine
        .pack
        .catalog()
        .program(trigger.condition_program.unwrap())
        .unwrap();
    let bind = |captured: &[TypedValue]| {
        super::for_program(
            engine.rules_query(),
            &ObjectReference::Live(source),
            A,
            trigger,
            program,
            captured,
            ability_id,
        )
        .unwrap()
        .unwrap()
    };
    assert!(
        super::for_program(
            engine.rules_query(),
            &ObjectReference::Live(source),
            A,
            trigger,
            program,
            &[],
            ability_id,
        )
        .is_err()
    );
    assert!(matches!(
        bind(&[TypedValue::Player(A)]).as_slice(),
        [RuntimeValue::Player(A), RuntimeValue::Player(A)]
    ));
    assert!(matches!(
        bind(&[TypedValue::Player(B)]).as_slice(),
        [RuntimeValue::Player(A), RuntimeValue::Player(B)]
    ));
}
