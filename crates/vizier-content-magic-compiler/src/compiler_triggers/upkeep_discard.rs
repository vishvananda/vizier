#[cfg(test)]
pub(crate) fn assert_packet_contract() {
    tests::attached_upkeep_discard_or_sacrifice_compiles_typed_resolution();
}

#[cfg(test)]
pub(super) mod tests {
    use crate::{
        ResolutionPaymentCostSpec, ResolutionPaymentOutcome, TriggerControllerScope, TriggerStep,
    };

    pub(super) fn attached_upkeep_discard_or_sacrifice_compiles_typed_resolution() {
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "At the beginning of your upkeep, sacrifice this creature unless you discard a card.",
            "Creature — Horror",
        );
        let ability = &card.abilities[0];
        let trigger = ability.spec.trigger.as_ref().expect("trigger");
        assert_eq!(trigger.step, Some(TriggerStep::Upkeep));
        assert_eq!(
            trigger.controller_scope,
            TriggerControllerScope::SourceController
        );
        let payment = ability
            .spec
            .resolution_payment
            .as_ref()
            .expect("discard choice");
        assert_eq!(
            payment.cost,
            ResolutionPaymentCostSpec::DiscardCards { count: 1 }
        );
        assert_eq!(payment.effect_on, ResolutionPaymentOutcome::Declined);
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::SacrificeObject,
                ..
            }
        )));
    }
}
