use crate::{
    AbilityAst, EffectSpec, SourceTapCondition, TriggerControllerScope, TriggerPlayer, TriggerStep,
};

pub(crate) fn additional_draw() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::step_trigger_ast(
            TriggerStep::Draw,
            TriggerControllerScope::AttachedController,
            SourceTapCondition::Any,
            EffectSpec::TriggerPlayerDraw {
                player: TriggerPlayer::ActivePlayer,
                count: 1,
            },
        ),
        "trigger.attached_controller_draw_step_additional_card",
        "trigger.draw_step_active_player_draw",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        AbilityAst, EffectSpec, SourceTapCondition, TriggerControllerScope, TriggerPlayer,
        TriggerStep,
    };

    pub(crate) fn attached_controller_draw_step_triggers_an_additional_active_player_draw() {
        let ability = crate::compiler_aura::compile_attached_fixture(
            "creature",
            "At the beginning of the draw step of enchanted creature's controller, that player draws an additional card.",
        );
        let ast = ability.ast;
        assert!(matches!(
            ast,
            AbilityAst::TriggeredEffects { trigger, effects, .. }
                if trigger.step == Some(TriggerStep::Draw)
                    && trigger.controller_scope == TriggerControllerScope::AttachedController
                    && trigger.source_tap_condition == SourceTapCondition::Any
                    && effects == [EffectSpec::TriggerPlayerDraw {
                        player: TriggerPlayer::ActivePlayer,
                        count: 1,
                    }]
        ));
    }
}
