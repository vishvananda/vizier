use crate::*;

pub(crate) fn renew_composed_counters_render_and_round_trip() {
    let base = default_ruleset().expect("ruleset");
    for (keyword, effect) in [
        ("", "Put two +1/+1 counters on target creature."),
        ("Lifelink", "Put a lifelink counter on target creature."),
        (
            "Reach",
            "Put two +1/+1 counters and a reach counter on target creature.",
        ),
        (
            "Trample",
            "Put a +1/+1 counter and a trample counter on target creature.",
        ),
    ] {
        for labelled in [false, true] {
            let activation = format!(
                "{}{{1}}{{G}}, Exile this card from your graveyard: {effect} Activate only as a sorcery.",
                if labelled { "Renew — " } else { "" }
            );
            let text = if keyword.is_empty() {
                activation
            } else {
                format!("{keyword}\n{activation}")
            };
            let mut keywords = Vec::new();
            if labelled {
                keywords.push("Renew");
            }
            if !keyword.is_empty() {
                keywords.push(keyword);
            }
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000c208",
                "name": "Generic Renewal Subject", "layout": "normal",
                "type_line": "Creature", "power": "2", "toughness": "3",
                "oracle_text": text, "keywords": keywords,
            })
            .to_string();
            let compiled = compile_json_line(&source, &base).expect("compile");
            assert_eq!(compiled.abilities.len(), 1, "ability word adds no ability");
            let spec = &compiled.abilities[0].spec;
            let activation = spec.activation.as_ref().expect("renew activation");
            assert_eq!(spec.active_zones, [AbilityZone::Graveyard]);
            assert_eq!(
                activation.source_disposition,
                ActivationSourceDisposition::Exile
            );
            assert_eq!(activation.timing, ActivationTiming::Sorcery);
            let evidence = draft_evidence(&[compiled]).expect("evidence");
            let bytes = compile_cardpack_artifact(&source, &evidence).expect("artifact");
            let loaded = load_cardpack(&bytes).expect("decode");
            assert_eq!(encode_cardpack(&loaded).expect("encode"), bytes);
            let report = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
                .render_card(loaded.catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&loaded.catalog).expect("render"), text);
        }
    }
}
