use crate::{
    AbilityZone, ActivationTracking, AdditionalCostExtension, AdditionalCostSpec, ReminderPolicy,
    RulesTextRenderer,
};

fn source(type_line: &str, text: &str) -> String {
    let mut card = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f057",
        "name": "Generic Forecast Subject", "layout": "normal",
        "type_line": type_line, "mana_cost": "{3}", "oracle_text": text,
        "keywords": ["Forecast"],
    });
    if type_line.starts_with("Creature") {
        card["power"] = "2".into();
        card["toughness"] = "2".into();
    }
    card.to_string()
}

pub(crate) fn forecast_composes_effects_and_round_trips() {
    let base = crate::default_ruleset().unwrap();
    for (type_line, reveal, effect) in [
        (
            "Creature — Spirit",
            "creature",
            "Target creature gains shadow until end of turn.",
        ),
        (
            "Instant",
            "card",
            "Target creature gets +1/+1 until end of turn.",
        ),
        ("Enchantment", "card", "Tap target creature."),
        (
            "Creature — Knight",
            "card",
            "Whenever target creature deals damage this turn, you gain that much life.",
        ),
        (
            "Creature — Knight",
            "creature",
            "Whenever target creature deals damage this turn, you gain that much life.",
        ),
    ] {
        let text = format!("Forecast — {{1}}{{W}}, Reveal this {reveal} from your hand: {effect}");
        let source = source(type_line, &text);
        let compiled = crate::compile_oracle_fixture(&source, &base)
            .unwrap_or_else(|error| panic!("{text}: {error:?}"));
        let spec = &compiled.abilities[0].spec;
        assert_eq!(spec.active_zones, [AbilityZone::Hand]);
        assert_eq!(
            spec.activation.as_ref().unwrap().tracking,
            ActivationTracking::OnceEachTurn
        );
        assert_eq!(
            spec.additional_costs,
            [AdditionalCostSpec::Extension(
                AdditionalCostExtension::ForecastReveal {
                    creature_word: false,
                }
            )]
        );
        assert_eq!(
            spec.activation.as_ref().unwrap().timing,
            crate::ActivationTiming::during_step(crate::TriggerStep::Upkeep, true)
        );
        let ruleset = crate::ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &ruleset).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        assert_eq!(
            crate::encode_cardpack(&crate::load_cardpack(&bytes).unwrap()).unwrap(),
            bytes
        );
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}

pub(crate) fn forecast_rejects_missing_reveal_and_extra_limits() {
    let base = crate::default_ruleset().unwrap();
    for text in [
        "Forecast",
        "Forecast — {W}: Tap target creature.",
        "Forecast — {W}, Reveal another card from your hand: Tap target creature.",
        "Forecast — {W}, Reveal this card from your hand: Tap target creature. Activate only once each turn.",
    ] {
        assert!(
            crate::compile_oracle_fixture(&source("Creature — Spirit", text), &base).is_err(),
            "{text}"
        );
    }
}
