use crate::{AbilityAst, EffectCondition, EffectSpec, compile_json_line, default_ruleset};

pub(crate) fn infusion_compiles_renders_and_roundtrips() {
    let ruleset = default_ruleset().unwrap();
    for (index, (text, type_line, keywords)) in [
        ("Infusion — This creature gets +2/+0 as long as you gained life this turn.", "Creature", vec!["Infusion"]),
        ("Infusion — Creatures you control get +1/+0 and have trample as long as you gained life this turn.", "Creature", vec!["Infusion"]),
        ("Destroy target creature.\nInfusion — If you gained life this turn, that creature's controller loses 3 life.", "Instant", vec!["Infusion"]),
        ("Infusion — When this creature enters, put two +1/+1 counters on it if you gained life this turn.", "Creature", vec!["Infusion"]),
        ("Menace\nInfusion — This creature gets +2/+0 as long as you gained life this turn.", "Creature", vec!["Infusion", "Menace"]),
        ("Ward {1}\nInfusion — Creatures you control get +1/+0 and have trample as long as you gained life this turn.", "Creature", vec!["Infusion", "Ward"]),
        ("Reach, vigilance\nInfusion — When this creature enters, put two +1/+1 counters on it if you gained life this turn.", "Creature", vec!["Infusion", "Reach", "Vigilance"]),
        ("Infusion — This creature gets +0/+3 as long as you gained life this turn.", "Creature", vec!["Infusion"]),
    ].into_iter().enumerate() {
        let source = serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-{:012x}", 6100 + index),
            "name": format!("Generic Infusion Subject {index}"), "layout": "normal", "mana_cost": "{2}{B}",
            "type_line": type_line, "oracle_text": text, "keywords": keywords,
            "power": if type_line == "Creature" { Some("2") } else { None },
            "toughness": if type_line == "Creature" { Some("3") } else { None },
        }).to_string();
        let card = compile_json_line(&source, &ruleset).unwrap_or_else(|error| panic!("{text}: {error:?}"));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:?} PROGRAMS {:?}", report.errors, catalog.programs);
        assert_eq!(report.plain_text(&catalog).unwrap(), text.replace(", vigilance", ", Vigilance"));
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let decoded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(decoded.catalog, catalog);
        assert_eq!(crate::encode_cardpack(&decoded).unwrap(), bytes);
    }
}

pub(crate) fn trailing_condition_is_checked_at_resolution() {
    let text =
        "When this creature enters, put two +1/+1 counters on it if you gained life this turn.";
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-0000000017d4",
        "name": "Generic Infusion Subject", "layout": "normal",
        "type_line": "Creature", "mana_cost": "{2}{B}", "oracle_text": text,
        "power": "2", "toughness": "3",
    })
    .to_string();
    let card = compile_json_line(&source, &default_ruleset().unwrap()).expect(text);
    let ast = &card.abilities[0].ast;
    let AbilityAst::TriggeredEffects {
        trigger, effects, ..
    } = ast
    else {
        panic!("trigger");
    };
    assert!(
        trigger.intervening_condition.is_none(),
        "trailing if is tested at resolution, not trigger time"
    );
    assert!(matches!(
        effects.as_slice(),
        [EffectSpec::Conditional {
            condition: EffectCondition::SourceControllerGainedLifeThisTurn,
            otherwise: None,
            ..
        }]
    ));
}
