use super::*;
use crate::{ReminderPolicy, RulesTextRenderer, build_catalog, default_ruleset, ruleset_for_cards};

pub(crate) fn artifact_count_variants_compile_decode_and_render_without_identity() {
    let ruleset = default_ruleset().unwrap();
    for (index, (kind, text)) in [
        (
            "Creature",
            "This creature gets +1/+0 for each artifact you control.",
        ),
        (
            "Artifact Creature",
            "This creature gets +2/+3 for each artifact you control.",
        ),
        (
            "Creature",
            "This creature gets +0/+2 for each artifact you control.",
        ),
        (
            "Creature",
            "Flying\nThis creature gets +1/+1 for each artifact you control.",
        ),
        ("Land", "{T}: Add {U} for each artifact you control."),
        ("Artifact", "{T}: Add {G} for each artifact you control."),
    ]
    .into_iter()
    .enumerate()
    {
        let mut source = serde_json::json!({"oracle_id": format!("00000000-0000-4000-8000-{:012x}", index + 4000),
            "name": format!("Generic Artifact Counter {index}"), "layout": "normal", "type_line": kind, "oracle_text": text});
        if text.starts_with("Flying") {
            source["keywords"] = serde_json::json!(["Flying"]);
        }
        if kind.contains("Creature") {
            source["power"] = "1".into();
            source["toughness"] = "2".into();
        }
        let compiled = crate::compile_oracle_fixture(&source.to_string(), &ruleset).unwrap();
        if kind.contains("Creature") {
            assert!(matches!(
                crate::decode_static_operation(&compiled.abilities.last().unwrap().program),
                Ok(crate::StaticOperation::ModifyPowerToughnessByCount {
                    count: CharacteristicCount::SourceControllerArtifacts,
                    ..
                })
            ));
        } else {
            assert!(
                compiled.abilities[0]
                    .program
                    .operations
                    .iter()
                    .any(|op| matches!(
                        op,
                        Operation::Query {
                            kind: QueryKind::ObjectCharacteristicCount,
                            ..
                        }
                    ))
            );
        }
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source.to_string(), &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = build_catalog(vec![compiled], &linked).unwrap();
        assert_eq!(catalog.canonical_hash(), loaded.catalog.canonical_hash());
        if !kind.contains("Creature") {
            let mut invalid = loaded.catalog.clone();
            let id = invalid.abilities[0].programs.resolution.unwrap();
            let program = &mut invalid.programs[usize::try_from(id.index()).unwrap()];
            for operation in &mut program.operations {
                if let Operation::Query { kind: query, .. } = operation {
                    *query = QueryKind::ObjectCounterCount;
                }
            }
            assert!(crate::catalog_ability_shapes(&invalid).is_err());
        }
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
    }
}

pub(crate) fn scaled_count_decoder_rejects_wrong_dataflow() {
    let program =
        static_power_toughness_program(CharacteristicCount::SourceControllerArtifacts, 2, 3);
    assert_eq!(
        crate::decode_static_operation(&program),
        Ok(crate::StaticOperation::ModifyPowerToughnessByCount {
            subject_count: false,
            count: CharacteristicCount::SourceControllerArtifacts,
            power: 2,
            toughness: 3
        })
    );
    let mut mutant = program.clone();
    if let Operation::CheckedMultiply { left, .. } = &mut mutant.operations[4] {
        *left = Register::new(1, ValueType::Int);
    }
    assert!(crate::decode_static_operation(&mutant).is_err());
    let mut mutant = program;
    if let Operation::ConstInt { value, .. } = &mut mutant.operations[0] {
        *value = 999;
    }
    assert!(crate::decode_static_operation(&mutant).is_err());
}
