//! Switching preserves signed values and exact target identity.
use super::*;
use crate::{CardPack, MagicEngine};
use vizier_core::{CheckedI64, MatchId, PlayerId};

#[test]
fn switching_zero_negative_and_repeated_values_preserves_target() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000ca74","name":"Switch Base","layout":"normal","type_line":"Creature — Bear","power":"1","toughness":"4","oracle_text":""}"#;
    let pack = CardPack::from_json_lines(source).unwrap();
    let card = pack.id_for_name("Switch Base").unwrap();
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([119; 16]),
        [119; 32],
        pack,
        [(PlayerId(1), vec![card]), (PlayerId(2), vec![card])],
        1,
    )
    .unwrap();
    let objects = engine
        .state
        .objects()
        .iter()
        .map(|(id, _)| id)
        .collect::<Vec<_>>();
    let target = objects[0];
    let captured = [TypedValue::Object(ObjectReference::Live(target))];
    let operation = CharacteristicEffectOperation::SwitchPowerToughness { target_capture: 0 };
    let rules = CharacteristicRules::default();
    for (power, toughness) in [(0, 4), (-3, 2), (2, -3), (0, 0)] {
        let mut current = engine.current_characteristics(target).unwrap();
        current.power = Some(CheckedI64::new(power));
        current.toughness = Some(CheckedI64::new(toughness));
        let original = current.clone();
        apply_effect_operation(
            &engine.state,
            engine.pack.catalog(),
            &rules,
            operation,
            &captured,
            objects[1],
            &mut current,
        )
        .unwrap();
        assert_eq!(current, original);
        apply_effect_operation(
            &engine.state,
            engine.pack.catalog(),
            &rules,
            operation,
            &captured,
            target,
            &mut current,
        )
        .unwrap();
        assert_eq!(
            (
                current.power.unwrap().get(),
                current.toughness.unwrap().get()
            ),
            (toughness, power)
        );
        apply_effect_operation(
            &engine.state,
            engine.pack.catalog(),
            &rules,
            operation,
            &captured,
            target,
            &mut current,
        )
        .unwrap();
        assert_eq!(current, original);
        assert!(matches!(
            apply_effect_operation(
                &engine.state,
                engine.pack.catalog(),
                &rules,
                operation,
                &[],
                target,
                &mut current
            ),
            Err(CharacteristicError::MissingEffectCapture)
        ));
    }
}
