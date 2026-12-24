use crate::compiler_splice::SpliceQualificationSpec;
use vizier_content_magic::{SpliceQualification, TypeLine};

fn source(text: &str, kind: &str, cost: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000004747",
        "name": "Generic Splice Subject", "layout": "normal", "mana_cost": cost,
        "type_line": kind, "oracle_text": text, "keywords": ["Splice"]
    })
    .to_string()
}

#[cfg(feature = "oracle-grammar")]
#[test]
fn typed_splice_costs_bind_to_their_own_printed_clause() {
    let exile = "Splice onto Arcane—Exile four cards from your graveyard.";
    let sacrifice = "Splice onto Arcane—Sacrifice two Mountains.";
    let text = format!("Draw a card.\n{exile}\n{sacrifice}");
    let input = source(&text, "Instant — Arcane", "{1}{U}");
    let ruleset = crate::default_ruleset().unwrap();
    let compiled = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_json_line(&input, &ruleset)
        .unwrap();
    let costs = &compiled.card.faces[0].splice;
    assert_eq!(costs.len(), 2);
    assert!(matches!(
        costs[0].additional_costs.as_slice(),
        [crate::AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::ExileCardsFromYourGraveyard {
                count: 4,
                card_types,
                exclude_source: false,
            }
        )] if card_types.is_empty()
    ));
    assert!(matches!(
        costs[1].additional_costs.as_slice(),
        [crate::AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::SacrificePermanents { count: 2, .. }
        )]
    ));
    for (index, (origin, clause)) in compiled
        .frame_syntax
        .iter()
        .zip([exile, sacrifice])
        .enumerate()
    {
        assert_eq!(
            origin.value().subject,
            crate::FrameSyntaxSubject::SpliceCost(index)
        );
        assert_eq!(origin.value().clause_index, index + 1);
        assert_eq!(origin.value().clause, clause);
    }
    assert_eq!(compiled.frame_syntax.len(), 2);
}

pub(crate) fn oracle_lowering_catalog_round_trip_and_rendering() {
    crate::compiler_splice::other_cost::tests::other_splice_costs_compile_roundtrip_hash_and_render(
    );
    crate::compiler_splice::other_cost::tests::conditional_splice_destruction_uses_typed_guards_and_renders();
    crate::compiler_splice::nonmana::tests::sacrifice_splice_catalog_hash_roundtrip_and_render();
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (effect, quality, cost, mana_cost, kind) in [
        ("Draw a card.", "Arcane", "{1}{U}", "", "Instant — Arcane"),
        (
            "Add {R}{R}{R}.",
            "Arcane",
            "{1}{R}",
            "{1}{R}",
            "Instant — Arcane",
        ),
        (
            "You gain 3 life.",
            "Arcane",
            "{1}{G}",
            "{1}{G}",
            "Instant — Arcane",
        ),
        (
            "Draw a card.",
            "instant or sorcery",
            "{2}{U}",
            "{1}{U}",
            "Instant",
        ),
    ] {
        let text = format!("{effect}\nSplice onto {quality} {cost}");
        let oracle = if mana_cost.is_empty() {
            format!("(Nonexistent mana costs can't be paid.)\n{text}")
        } else {
            text.clone()
        };
        let json = source(&oracle, kind, mana_cost);
        let compiled = crate::compile_json_line(&json, &ruleset).expect("Oracle compile");
        assert!(compiled.coverage.diagnostics.is_empty());
        assert_eq!(compiled.card.faces[0].splice.len(), 1);
        assert!(
            !compiled
                .card
                .keywords
                .iter()
                .any(|keyword| keyword == "Splice")
        );
        let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
        let bytes = crate::compile_cardpack_artifact(&json, &evidence).expect("catalog encode");
        let loaded = crate::load_cardpack(&bytes).expect("catalog decode");
        let face = &loaded.catalog.faces[0];
        assert_eq!(
            loaded
                .catalog
                .cost(face.mana_cost)
                .unwrap()
                .symbols
                .is_empty(),
            mana_cost.is_empty()
        );
        let splice = &face.splice[0];
        assert_ne!(splice.cost, face.mana_cost);
        let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id)
            .plain_text(&loaded.catalog)
            .expect("render");
        assert_eq!(rendered, text);
        match &splice.qualification {
            SpliceQualification::Subtype(subtype) => {
                assert_eq!(
                    loaded
                        .catalog
                        .registries
                        .subtypes
                        .get(*subtype)
                        .unwrap()
                        .external_id,
                    quality
                );
                assert!(splice.qualification.matches(&face.type_line));
                let mut host = face.type_line.clone();
                host.subtypes.clear();
                assert!(!splice.qualification.matches(&host));
            }
            SpliceQualification::CardTypes(types) => {
                assert_eq!(types.len(), 2);
                for kind in types {
                    assert!(splice.qualification.matches(&TypeLine {
                        supertypes: [].into(),
                        card_types: [*kind].into(),
                        subtypes: [].into(),
                    }));
                }
                assert!(!splice.qualification.matches(&TypeLine {
                    supertypes: [].into(),
                    card_types: [].into(),
                    subtypes: [].into(),
                }));
            }
        }
    }
}

pub(crate) fn keyword_metadata_is_optional_and_does_not_admit_incomplete_splice() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let mut json: serde_json::Value = serde_json::from_str(&source(
        "Draw a card.\nSplice onto Arcane {U}",
        "Instant",
        "{U}",
    ))
    .unwrap();
    json.as_object_mut().unwrap().remove("keywords");
    let compiled =
        crate::compile_json_line(&json.to_string(), &ruleset).expect("metadata-free splice");
    assert_eq!(compiled.card.faces[0].splice.len(), 1);
    for text in [
        "Draw a card.\nSplice",
        "Draw a card.\nSplice onto Arcane U",
        "Draw a card.\nSplice onto Arcane {Q}",
        "Draw a card.\nSplice onto instant and sorcery {U}",
        "Draw a card.\nSplice onto Arcane {U}\nUnsupported extra ability.",
    ] {
        json["oracle_text"] = text.into();
        assert!(
            crate::compile_json_line(&json.to_string(), &ruleset).is_err(),
            "{text}"
        );
        json["keywords"] = serde_json::json!(["Splice"]);
        assert!(
            crate::compile_json_line(&json.to_string(), &ruleset).is_err(),
            "{text}"
        );
        json.as_object_mut().unwrap().remove("keywords");
    }
    json["oracle_text"] = "Draw a card.".into();
    json["keywords"] = serde_json::json!(["Splice"]);
    assert!(crate::compile_json_line(&json.to_string(), &ruleset).is_err());
}

pub(crate) fn evidence_commits_splice_qualification_cost_and_order() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let json = source(
        "Draw a card.\nSplice onto Arcane {U}\nSplice onto instant or sorcery {2}{U}",
        "Instant",
        "{U}",
    );
    let compiled = crate::compile_json_line(&json, &ruleset).expect("compile");
    let original = compiled.structured_evidence_hash();
    let mut changed = compiled.clone();
    changed.card.faces[0].splice[0].mana_cost.symbols = vec![
        crate::ManaSymbol::Generic(2),
        crate::ManaSymbol::Kind(crate::ManaKind::Blue),
    ];
    assert_ne!(original, changed.structured_evidence_hash());
    changed = compiled.clone();
    changed.card.faces[0].splice[0].qualification =
        SpliceQualificationSpec::Subtype("Demon".to_owned());
    assert_ne!(original, changed.structured_evidence_hash());
    changed = compiled.clone();
    changed.card.faces[0].splice.reverse();
    assert_ne!(original, changed.structured_evidence_hash());
}
