#[cfg(test)]
pub(crate) mod tests {

    pub(crate) fn assert_source_death_draw_contract() {
        use crate::{AbilityAst, EffectSpec, TriggerPlayer};

        super::artifact_tests::artifact_death_draw_compiles_renders_and_roundtrips();
        super::aura_attached_tests::attached_creature_death_draw_renders_dies();
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "When this creature dies, draw a card.",
            "Creature — Human",
        );
        let ability = &card.abilities[0];
        let ast = &ability.ast;
        let syntax = &ability.syntax_form;
        let mechanic = &ability.mechanic_id;
        assert_eq!(syntax, "trigger.source_dies_draw");
        assert_eq!(mechanic, "trigger.source_death_controller_draw");
        assert!(matches!(ast, AbilityAst::TriggeredEffects { effects, .. }
        if matches!(effects.as_slice(), [EffectSpec::TriggerPlayerDraw {
            player: TriggerPlayer::AbilityController, count: 1
        }])));
    }
}

#[cfg(test)]
mod artifact_tests;
#[cfg(test)]
#[path = "source_dies_draw/aura_attached_tests.rs"]
mod aura_attached_tests;
