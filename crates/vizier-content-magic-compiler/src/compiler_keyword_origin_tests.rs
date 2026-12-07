//! Printed keyword procedures retain real registrations and existing frame policy.
use crate::{CompiledCard, compile_oracle_fixture, default_ruleset};

fn source(text: &str, keywords: &[&str]) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000084", "name": "Keyword Probe",
        "layout": "normal", "type_line": "Creature — Elemental", "mana_cost": "{5}",
        "power": "2", "toughness": "2", "oracle_text": text, "keywords": keywords,
    })
    .to_string()
}
fn compile(text: &str, keywords: &[&str]) -> CompiledCard {
    compile_oracle_fixture(&source(text, keywords), &default_ruleset().unwrap())
        .unwrap_or_else(|error| panic!("{text}: {error:?}"))
}

#[test]
fn printed_keyword_procedures_bind_typed_abilities_and_retained_evidence() {
    for (text, keyword, form) in [
        ("Evoke {1}{G}", "Evoke", "keyword.evoke_mana"),
        (
            "Evoke—Exile a green card from your hand.",
            "Evoke",
            "keyword.evoke_mana",
        ),
        ("Madness {2}{B}", "Madness", "keyword.madness_mana"),
        ("Suspend 3—{U}", "Suspend", "keyword.suspend_mana"),
        ("Warp {3}", "Warp", "keyword.warp"),
    ] {
        let card = compile(text, &[keyword]);
        let index = card
            .abilities
            .iter()
            .position(|ability| ability.syntax_form == form)
            .unwrap_or_else(|| panic!("missing {form} for {text}"));
        let printed = &card.abilities[index];
        assert_eq!((printed.face_index, printed.ordinal), (0, 0));
        assert_eq!(printed.source, text);
        assert!(card.coverage.syntax_forms.contains(form));
        let mut changed = card.clone();
        changed.abilities[index].source.clear();
        crate::draft_evidence(&[card]).unwrap();
        assert!(crate::draft_evidence(&[changed]).is_err());
    }
}

#[test]
fn keyword_slots_keep_distinct_costs_and_duplicate_diagnostics() {
    let card = compile(
        "Evoke {1}{G}\nMadness {2}{B}\nSuspend 3—{U}",
        &["Evoke", "Madness", "Suspend"],
    );
    let face = &card.card.faces[0];
    assert_eq!(
        face.evoke_cost.as_ref().unwrap().symbols,
        [
            crate::ManaSymbol::Generic(1),
            crate::ManaSymbol::Kind(crate::ManaKind::Green)
        ]
    );
    assert_eq!(
        face.madness_cost.as_ref().unwrap().symbols,
        [
            crate::ManaSymbol::Generic(2),
            crate::ManaSymbol::Kind(crate::ManaKind::Black)
        ]
    );
    let suspend = face.suspend.as_ref().unwrap();
    assert_eq!(suspend.time_counters, 3);
    assert_eq!(
        suspend.mana_cost.symbols,
        [crate::ManaSymbol::Kind(crate::ManaKind::Blue)]
    );
    assert_eq!(
        card.abilities
            .iter()
            .map(|a| (a.ordinal, a.syntax_form.as_str()))
            .collect::<Vec<_>>(),
        [
            (0, "keyword.evoke_mana"),
            (1, "keyword.madness_mana"),
            (2, "keyword.suspend_mana")
        ]
    );
    for (text, keyword) in [
        ("Evoke {G}", "Evoke"),
        ("Madness {B}", "Madness"),
        ("Suspend 2—{U}", "Suspend"),
    ] {
        let repeated = format!("{text}\n{text}");
        compile_oracle_fixture(&source(&repeated, &[keyword]), &default_ruleset().unwrap())
            .expect_err("duplicate printed procedure");
    }
    for text in [
        "Evoke—Exile a colorless card from your hand.",
        "Evoke—Exile a green card from your hand, pay 2 life.",
        "Madness {B}, pay 3 life",
        "Suspend 3—{U}, draw a card",
        "Warp {X}",
    ] {
        assert!(
            compile_oracle_fixture(&source(text, &[]), &default_ruleset().unwrap()).is_err(),
            "{text}"
        );
    }
}

#[test]
fn warp_permission_and_generated_companion_do_not_fabricate_origins() {
    let text = format!(
        "{}\nWarp—{{B}}, Pay 2 life.",
        crate::compiler_warp::GRAVEYARD
    );
    let card = compile(&text, &["Warp"]);
    let printed = card
        .abilities
        .iter()
        .find(|ability| ability.syntax_form == "keyword.warp")
        .unwrap();
    assert_eq!(
        printed.ordinal, 1,
        "permission clause keeps its source position"
    );
    assert!(
        matches!(&printed.ast, crate::AbilityAst::ActivatedEffects { activation, additional_costs, .. }
        if activation.active_zones.as_deref() == Some(&[crate::AbilityZone::Hand, crate::AbilityZone::Graveyard][..])
        && matches!(additional_costs.as_slice(), [crate::AdditionalCostSpec::PayLife(crate::NumberExpr::Constant(2))]))
    );
    assert!(
        card.abilities.len() > 1,
        "Warp retains its generated end-step companion"
    );
    assert!(
        card.abilities
            .iter()
            .filter(|a| a.syntax_form != "keyword.warp")
            .all(|a| a.spec.kind == crate::AbilityKind::Triggered)
    );
    let hand_only = compile("Warp—{B}, Pay 2 life.", &["Warp"]);
    assert_eq!(hand_only.abilities[0].syntax_form, printed.syntax_form);
    assert_ne!(hand_only.abilities[0].spec, printed.spec);
}

#[test]
fn structured_keyword_procedures_keep_unparsed_origins() {
    for (text, keyword) in [("Evoke {G}", "Evoke"), ("Madness {B}", "Madness")] {
        let card = crate::compile_structured_card(
            serde_json::from_str(&source(text, &[keyword])).unwrap(),
            &[],
            &default_ruleset().unwrap(),
        )
        .unwrap();
        assert!(!card.abilities.is_empty());
        assert!(card.abilities.iter().all(|a| a.syntax_origin.is_none()));
    }
}

#[test]
fn station_printed_keywords_keep_origins_apart_from_inferred_animation() {
    let text = "Station\n2+ | Flying, haste";
    let mut value: serde_json::Value = serde_json::from_str(&source(text, &["Station"])).unwrap();
    value["type_line"] = "Artifact — Spacecraft".into();
    let card = compile_oracle_fixture(&value.to_string(), &default_ruleset().unwrap()).unwrap();
    assert_eq!(card.abilities.len(), 3);
    assert_eq!(card.abilities[0].syntax_form, "keyword.station");
    assert_eq!(card.abilities[1].syntax_form, "station.creature");
    assert_eq!(card.abilities[1].source, "2+ | Flying, haste");
    assert_eq!(card.abilities[2].syntax_form, "station.abilities");
    assert_eq!(card.abilities[2].source, "Flying, haste");
    assert_eq!(card.abilities[2].ordinal, 1);
    let typed = &card.abilities[2].spec;
    assert!(matches!(
        &typed.effects[0],
        crate::EffectSpec::Conditional {
            condition: crate::EffectCondition::SourceCounterCountAtLeast { count: 2, .. },
            ..
        }
    ));
}
