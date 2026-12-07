use crate::state::{CharacteristicEffectOperation, CharacteristicRules};

pub(super) fn register(rules: &mut CharacteristicRules) {
    rules
        .register_effect_operation(
            super::SET_CARD_NAME_EFFECT,
            CharacteristicEffectOperation::SetCardName {
                target_capture: 0,
                name_capture: 1,
            },
        )
        .expect("unique name change operation");
    rules
        .register_effect_operation(
            super::GRANT_SUPERTYPE_EFFECT,
            CharacteristicEffectOperation::GrantSupertype {
                target_capture: 0,
                supertype_capture: 1,
            },
        )
        .expect("unique built-in effect operation");
    rules
        .register_effect_operation(
            super::REMOVE_SUPERTYPE_EFFECT,
            CharacteristicEffectOperation::RemoveSupertype {
                target_capture: 0,
                supertype_capture: 1,
            },
        )
        .expect("unique built-in effect operation");
}
