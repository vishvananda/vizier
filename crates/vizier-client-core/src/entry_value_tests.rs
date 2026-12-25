use super::*;

#[test]
fn optional_payment_elections_reach_the_rendered_model() {
    for (kicker_available, buyback_available) in [(false, false), (true, false), (false, true)] {
        let request = mtg::TypedDecision {
            decision: Some(core::DecisionId { value: 87 }),
            decision_revision: 4,
            subject: Some(core::PlayerId { value: 1 }),
            authority: Some(core::PlayerId { value: 1 }),
            cancelable: true,
            prompt: "Pay costs".to_owned(),
            request: Some(mtg::typed_decision::Request::ManaPayment(
                mtg::ManaPaymentRequest {
                    kicker_available,
                    buyback_available,
                    ..Default::default()
                },
            )),
        };
        let model = crate::render::render_decision(&request).expect("payment render");
        let payment = model.payment.expect("payment decision");
        assert_eq!(payment.kicker_available, kicker_available);
        assert_eq!(payment.buyback_available, buyback_available);
        let json = serde_json::to_value(payment).expect("rendered payment");
        assert_eq!(json["kicker_available"], kicker_available);
        assert_eq!(json["buyback_available"], buyback_available);
    }
}

#[test]
fn entry_value_labels_reach_the_render_model_without_changing_option_ids() {
    let mut request = mtg::TypedDecision {
        decision: Some(core::DecisionId { value: 87 }),
        decision_revision: 4,
        subject: Some(core::PlayerId { value: 1 }),
        authority: Some(core::PlayerId { value: 1 }),
        cancelable: false,
        prompt: "Choose a color".to_owned(),
        request: Some(mtg::typed_decision::Request::Modes(
            mtg::ModeSelectionRequest {
                allow_repetition: false,
                budget: None,
                weights: vec![],
                minimum: 1,
                maximum: 1,
                modes: vec![1, 2],
                labels: vec![
                    mtg::ModeOptionLabel {
                        mode: 2,
                        label: "Blue".to_owned(),
                    },
                    mtg::ModeOptionLabel {
                        mode: 1,
                        label: "White".to_owned(),
                    },
                ],
            },
        )),
    };
    let rendered = crate::render::render_decision(&request).expect("mode render");
    assert_eq!(rendered.modes, [1, 2]);
    assert_eq!(rendered.mode_labels[&1], "White");
    assert_eq!(rendered.mode_labels[&2], "Blue");
    assert!(!rendered.cancelable);
    let json = serde_json::to_value(&rendered).expect("client model");
    assert_eq!(json["mode_labels"]["2"], "Blue");
    let Some(mtg::typed_decision::Request::Modes(modes)) = &mut request.request else {
        panic!("modes");
    };
    modes.labels.clear();
    let rendered = crate::render::render_decision(&request).expect("legacy unlabeled modes");
    assert_eq!(rendered.modes, [1, 2]);
    assert!(
        serde_json::to_value(rendered)
            .expect("model")
            .get("mode_labels")
            .is_none()
    );
}
