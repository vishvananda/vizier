pub(crate) fn counter_payment(counter: crate::CounterKind) -> crate::ResolutionPaymentSpec {
    crate::ResolutionPaymentSpec {
        cost: crate::ResolutionPaymentCostSpec::SourceCounters {
            counter,
            amount: crate::ResolutionNumberExpression::ResolutionVariable { variable: 0 },
        },
        payer: crate::TriggerPlayer::AbilityController,
        effect_on: crate::ResolutionPaymentOutcome::Paid,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    }
}
