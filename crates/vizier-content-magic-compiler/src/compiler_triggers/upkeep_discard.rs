#[cfg(test)]
pub(crate) fn assert_packet_contract() {
    tests::attached_upkeep_discard_or_sacrifice_compiles_typed_resolution();
}

#[cfg(test)]
pub(super) mod tests {
    use crate::{
        AbilityAst, ResolutionPaymentCostSpec, ResolutionPaymentOutcome, TriggerControllerScope,
        TriggerStep,
    };

    pub(super) fn attached_upkeep_discard_or_sacrifice_compiles_typed_resolution() {
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "At the beginning of your upkeep, sacrifice this creature unless you discard a card.",
            "Creature — Horror",
        );
        let ability = &card.abilities[0];
        let syntax = &ability.syntax_form;
        let mechanic = &ability.mechanic_id;
        assert_eq!(
            syntax,
            "trigger.upkeep_controller_discard_or_sacrifice_source"
        );
        assert_eq!(mechanic, "trigger.resolution_discard_or_sacrifice_source");
        let AbilityAst::TriggeredEffects {
            trigger, effects, ..
        } = &ability.ast
        else {
            panic!("triggered effect");
        };
        assert_eq!(trigger.step, Some(TriggerStep::Upkeep));
        assert_eq!(
            trigger.controller_scope,
            TriggerControllerScope::SourceController
        );
        let payment = trigger.resolution_payment.as_ref().expect("discard choice");
        assert_eq!(
            payment.cost,
            ResolutionPaymentCostSpec::DiscardCards { count: 1 }
        );
        assert_eq!(payment.effect_on, ResolutionPaymentOutcome::Declined);
        assert_eq!(
            effects.as_slice(),
            [crate::EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice]
        );
    }
}
