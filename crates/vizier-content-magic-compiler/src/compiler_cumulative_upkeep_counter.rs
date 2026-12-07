#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn generic_counter_upkeep_round_trips_and_renders() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000aa1","name":"Generic Aging Elemental","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Elemental","oracle_text":"Cumulative upkeep—Put a -1/-1 counter on this creature. (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)","power":"4","toughness":"4","keywords":["Cumulative upkeep"]}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let card = crate::compile_json_line(source, &ruleset).expect("generic upkeep card");
        let payment = card
            .abilities
            .iter()
            .find_map(|ability| ability.spec.trigger.as_ref()?.resolution_payment.as_ref())
            .expect("cumulative upkeep payment");
        assert!(matches!(
            payment.cost,
            crate::ResolutionPaymentCostSpec::PerSourceCounterPlacement {
                counter: crate::CounterKind::Age,
                placed_counter: crate::CounterKind::MinusOneMinusOne,
                amount: 1,
            }
        ));
        let evidence = crate::draft_evidence(&[card]).expect("evidence");
        let bytes = crate::compile_cardpack_artifact(source, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&bytes).expect("round trip");
        assert_eq!(crate::encode_cardpack(&pack).expect("encode"), bytes);
        let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id)
            .plain_text(&pack.catalog)
            .expect("rendered upkeep");
        assert!(
            rendered.contains("Cumulative upkeep—Put a -1/-1 counter on this creature."),
            "{rendered}"
        );
    }
}
