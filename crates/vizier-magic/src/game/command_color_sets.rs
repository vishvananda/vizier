//! Readers of a resolved color set, one for each count of colors (rule 105.3).

use crate::state::{CharacteristicEffectOperation, CharacteristicRules};

pub(super) fn register(rules: &mut CharacteristicRules) {
    let set = |color_captures| CharacteristicEffectOperation::SetColors {
        target_capture: 0,
        color_captures,
    };
    // A set reads one capture for each color. A smaller set repeats its last
    // operand, which adds nothing to the union.
    let operations = [
        (
            super::SET_COLORLESS_EFFECT,
            CharacteristicEffectOperation::SetColorless { target_capture: 0 },
        ),
        (
            super::SET_COLOR_EFFECT,
            CharacteristicEffectOperation::SetColor {
                target_capture: 0,
                color_capture: 1,
            },
        ),
        (super::SET_TWO_COLORS_EFFECT, set([1, 2, 2, 2, 2])),
        (super::SET_THREE_COLORS_EFFECT, set([1, 2, 3, 3, 3])),
        (super::SET_FOUR_COLORS_EFFECT, set([1, 2, 3, 4, 4])),
        (super::SET_COLORS_EFFECT, set([1, 2, 3, 4, 5])),
    ];
    // The captures of an addition repeat its last color in the same way.
    let added = (
        super::ADD_COLORS_EFFECT,
        CharacteristicEffectOperation::AddColors {
            target_capture: 0,
            color_captures: [1, 2, 3, 4, 5],
        },
    );
    for (kind, operation) in operations.into_iter().chain([added]) {
        rules
            .register_effect_operation(kind, operation)
            .expect("unique color set operation");
    }
}
