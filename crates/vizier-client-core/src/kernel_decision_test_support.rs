fn payment_request(decision: u64) -> mtg::TypedDecision {
    mtg::TypedDecision {
        decision_revision: 4,
        subject: Some(core::PlayerId { value: 2 }),
        authority: Some(core::PlayerId { value: 1 }),
        cancelable: true,
        prompt: "Pay mana".to_owned(),
        decision: Some(core::DecisionId { value: decision }),
        request: Some(mtg::typed_decision::Request::ManaPayment(
            mtg::ManaPaymentRequest {
                assist_players: Vec::new(),
                assist_maximum: None,
                alternative_life_cost: None,
                allow_standalone_mana_activation: false,
                phyrexian_life_available: 0,
                teamwork_available: 0,
                kicker_available: false,
                second_kicker_available: false,
                replicate_available: Vec::new(),
                bargain_available: 0,
                buyback_available: false,
                remaining: vec![mtg::ManaRequirementView {
                    kind: mtg::ManaRequirementKind::Red as i32,
                    amount: 1,
                }],
                sources: Vec::new(),
                auto_pay_available: true,
                sacrifices: Vec::new(),
                suggested_sources: Vec::new(),
                floating: Vec::new(),
            },
        )),
    }
}
