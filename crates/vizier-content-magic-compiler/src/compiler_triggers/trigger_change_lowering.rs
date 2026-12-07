//! Lowerings for trigger effects that change a player or source state.

use vizier_rules::Program;

pub(super) fn lower(effect: &crate::TriggerEffect) -> Program {
    match effect {
        crate::TriggerEffect::DealDamageEqualToActivePlayerCharacteristicCount { selector } => {
            crate::compiler_trigger_cardpack_lowering::active_player_characteristic_damage_program(
                *selector,
            )
        }
        crate::TriggerEffect::PlayerChangeByHandSize {
            proposal,
            difference,
            ..
        } => crate::compiler_chosen_player::hand_size_change_program(*difference, *proposal),
        crate::TriggerEffect::DoubleSubjectControllerLife => super::attached_combat_life::lower(),
        crate::TriggerEffect::DamageSubjectControllerEqualToToughness => {
            crate::compiler_triggers::lowering::subject_toughness_damage_program()
        }
        crate::TriggerEffect::GainLifeAndDrawEqualToSubjectToughness => {
            super::attached_draw::subject_toughness_life_draw_program()
        }
        crate::TriggerEffect::PutPlusOneCounterOnSource => {
            crate::compiler_triggers::lowering::source_plus_one_counter_program()
        }
        crate::TriggerEffect::PutCounterOnSubject { counter, amount } => {
            crate::compiler_triggers::lowering::subject_counter_program(*counter, *amount)
        }
        crate::TriggerEffect::PutCounterOnPlayer { counter, amount } => {
            crate::compiler_triggers::lowering::player_counter_program(*counter, *amount)
        }
        _ => unreachable!("trigger change lowering received another effect"),
    }
}
