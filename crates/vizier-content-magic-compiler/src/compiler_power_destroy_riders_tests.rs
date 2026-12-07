use crate::{
    EffectRecipient, EffectSpec, PermanentType, ReminderPolicy, RulesTextRenderer,
    TargetSpecComparison, TargetSpecNumericValue, TargetSpecObjectRole, TargetSpecPredicate,
    compile_cardpack_artifact, compile_json_line, default_ruleset, draft_evidence, load_cardpack,
};
use vizier_rules::{ActionKind, Operation, ProposalKind};

fn source(name: &str, rider: &str, keyword: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000009891",
        "name": name,
        "layout": "normal",
        "mana_cost": "{2}{W}",
        "type_line": "Instant",
        "oracle_text": format!(
            "Destroy target creature with power 4 or greater.\n{rider}"
        ),
        "keywords": [keyword]
    })
    .to_string()
}

pub(crate) fn power_destroy_then_investigate_is_one_spell_resolution() {
    let card = compile_json_line(
        &source(
            "Generic Power Removal Investigator",
            "Investigate. (Create a Clue token. It's an artifact with \"{2}, Sacrifice this token: Draw a card.\")",
            "Investigate",
        ),
        &default_ruleset().expect("ruleset"),
    )
    .expect("compiled spell");
    assert_eq!(card.abilities.len(), 1);
    let ability = &card.abilities[0];
    assert!(matches!(
        ability.spec.targets.as_slice(),
        [target]
            if matches!(&target.predicate,
                TargetSpecPredicate::ObjectNumericComparison(comparison)
                    if comparison.role == TargetSpecObjectRole::Permanent
                        && comparison.required_types == [PermanentType::Creature]
                        && comparison.value == TargetSpecNumericValue::Power
                        && comparison.comparison == TargetSpecComparison::GreaterThanOrEqual)
    ));
    assert!(matches!(
        ability.spec.effects.as_slice(),
        [
            EffectSpec::DestroyObject {
                recipient: EffectRecipient::Target,
                ..
            },
            EffectSpec::CreateToken { token, .. }
        ] if token.permanent_types == [PermanentType::Artifact]
            && token.subtypes == ["Clue"]
    ));
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ProposeEvent {
            kind: ProposalKind::CreateToken,
            ..
        }
    )));
}

pub(crate) fn power_destroy_then_scry_resolves_destroy_before_the_library_choice() {
    let card = compile_json_line(
        &source(
            "Generic Power Removal Scryer",
            "Scry 2. (Look at the top two cards of your library, then put any number of them on the bottom and the rest on top in any order.)",
            "Scry",
        ),
        &default_ruleset().expect("ruleset"),
    )
    .expect("compiled spell");
    assert_eq!(card.abilities.len(), 1);
    let ability = &card.abilities[0];
    assert!(matches!(
        ability.spec.effects.as_slice(),
        [
            EffectSpec::DestroyObject {
                recipient: EffectRecipient::Target,
                ..
            },
            EffectSpec::ReorderRegionTop { count: 2, .. }
        ]
    ));
    let destroy = ability
        .program
        .operations
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::DestroyObject,
                    ..
                }
            )
        })
        .expect("destroy action");
    let scry = ability
        .program
        .operations
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::ReorderRegionTop,
                    ..
                }
            )
        })
        .expect("scry action");
    assert!(destroy < scry);
}

pub(crate) fn assigned_split_line_oracle_text_compiles_as_one_spell() {
    single_line_power_destroy_scry_one_roundtrips_for_both_spell_types();
    let cards = [
        serde_json::json!({
            "oracle_id": "bea6606c-ea9a-4199-a8cd-b35d7c47fd7b",
            "name": "Humble the Brute",
            "layout": "normal",
            "mana_cost": "{4}{W}",
            "type_line": "Instant",
            "oracle_text": "Destroy target creature with power 4 or greater.\nInvestigate.(Create a Clue token. It's an artifact with \"{2}, Sacrifice this token: Draw a card.\")",
            "keywords": ["Investigate"],
            "set": "SOI",
            "collector_number": "23"
        }),
        serde_json::json!({
            "oracle_id": "b433cf1f-a7f3-4b68-8bfb-e4196f6e3a12",
            "name": "Guiding Bolt",
            "layout": "normal",
            "mana_cost": "{2}{W}",
            "type_line": "Instant",
            "oracle_text": "Destroy target creature with power 4 or greater.\nScry 2. (Look at the top two cards of your library, then put any number of them on the bottom and the rest on top in any order.)",
            "keywords": ["Scry"],
            "set": "CLB",
            "collector_number": "24"
        }),
    ];
    let ruleset = default_ruleset().expect("ruleset");
    for source in cards {
        let name = source["name"].as_str().expect("name");
        let source = source.to_string();
        let card = compile_json_line(&source, &ruleset)
            .unwrap_or_else(|error| panic!("{name} should compile: {error:?}"));
        assert_eq!(card.abilities.len(), 1, "{name}");
        assert_eq!(card.abilities[0].spec.effects.len(), 2, "{name}");
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = compile_cardpack_artifact(&source, &evidence)
            .unwrap_or_else(|error| panic!("{name} should build a cardpack: {error:?}"));
        let pack = load_cardpack(&artifact).expect("loaded cardpack");
        assert_eq!(pack.catalog.cards.len(), 1, "{name}");
        let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{name}: {:?}", report.errors);
        let rendered = report.plain_text(&pack.catalog).expect("rendered text");
        let expected = if name == "Humble the Brute" {
            "Destroy target creature with power 4 or greater.\nInvestigate. (Create a Clue token. It's an artifact with \"{2}, Sacrifice this token: Draw a card.\")"
        } else {
            "Destroy target creature with power 4 or greater.\nScry 2."
        };
        assert_eq!(rendered, expected, "{name}");
        let original: serde_json::Value = serde_json::from_str(&source).expect("source JSON");
        assert_eq!(
            crate::normalize_oracle_for_comparison(
                &rendered,
                &original["keywords"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|keyword| keyword.as_str().unwrap().to_owned())
                    .collect::<Vec<_>>()
            )
            .unwrap(),
            crate::normalize_oracle_for_comparison(
                original["oracle_text"].as_str().unwrap(),
                &original["keywords"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|keyword| keyword.as_str().unwrap().to_owned())
                    .collect::<Vec<_>>()
            )
            .unwrap(),
            "source-blind Oracle comparison for {name}"
        );
    }
}

pub(crate) fn nonregenerating_riders_render_the_restriction() {
    let ruleset = default_ruleset().expect("ruleset");
    for (rider, keyword) in [("Scry 2.", "Scry"), ("Investigate.", "Investigate")] {
        let mut source: serde_json::Value =
            serde_json::from_str(&source("Generic Restricted Removal", rider, keyword)).unwrap();
        source["oracle_text"] = format!(
            "Destroy target creature with power 4 or greater. It can't be regenerated.\n{rider}"
        )
        .into();
        let card = compile_json_line(&source.to_string(), &ruleset).expect("compiled");
        let evidence = draft_evidence(std::slice::from_ref(&card)).unwrap();
        let artifact = compile_cardpack_artifact(&source.to_string(), &evidence).unwrap();
        let pack = load_cardpack(&artifact).unwrap();
        let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        let text = report.plain_text(&pack.catalog).unwrap();
        assert!(text.contains("It can't be regenerated."));
        assert!(text.contains(rider), "{text}");
    }
}

fn single_line_power_destroy_scry_one_roundtrips_for_both_spell_types() {
    let ruleset = default_ruleset().expect("ruleset");
    for (threshold, spell_type) in [(3, "Instant"), (4, "Sorcery")] {
        let mut source: serde_json::Value = serde_json::from_str(&source(
            "Generic Single Line Power Removal",
            "Scry 1.",
            "Scry",
        ))
        .expect("source JSON");
        source["type_line"] = spell_type.into();
        source["oracle_text"] = format!(
            "Destroy target creature with power {threshold} or greater. Scry 1. (Look at the top card of your library. You may put that card on the bottom.)"
        ).into();
        let card = compile_json_line(&source.to_string(), &ruleset).expect("compiled");
        assert_eq!(card.abilities.len(), 1);
        let evidence = draft_evidence(std::slice::from_ref(&card)).expect("evidence");
        let artifact = compile_cardpack_artifact(&source.to_string(), &evidence).expect("artifact");
        let pack = load_cardpack(&artifact).expect("pack");
        let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        let rendered = report.plain_text(&pack.catalog).expect("rendered");
        assert_eq!(
            rendered,
            format!("Destroy target creature with power {threshold} or greater.\nScry 1.")
        );
        assert_eq!(
            crate::normalize_oracle_for_comparison(&rendered, &["Scry".into()]).unwrap(),
            crate::normalize_oracle_for_comparison(
                source["oracle_text"].as_str().unwrap(),
                &["Scry".into()]
            )
            .unwrap(),
        );
    }
}
