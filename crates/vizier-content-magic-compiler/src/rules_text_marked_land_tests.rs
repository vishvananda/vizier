use crate::{AbilityKind, CounterKind, DefinitionCatalog};
use vizier_rules::{Operation, Program};

fn source(counter: CounterKind, land: &str, renamed: bool) -> serde_json::Value {
    let name = if renamed {
        "Generic Land Marker"
    } else {
        "Cyclopean Tomb"
    };
    let article = counter.source_article();
    let land_article = if land == "Island" { "an" } else { "a" };
    let counter = counter.source_name();
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000152", "name": name,
        "layout": "normal", "mana_cost": "{4}", "type_line": "Artifact",
        "oracle_text": format!("{{2}}, {{T}}: Put {article}{counter} counter on target non-{land} land. That land is {land_article} {land} for as long as it has {article}{counter} counter on it. Activate only during your upkeep.\nWhen this artifact is put into a graveyard from the battlefield, at the beginning of each of your upkeeps for the rest of the game, remove all {counter} counters from a land that {article}{counter} counter was put onto with this artifact but that {article}{counter} counter has not been removed from with this artifact.")
    })
}

fn catalog(row: &serde_json::Value) -> DefinitionCatalog {
    let ruleset = crate::default_ruleset().unwrap();
    let compiled = crate::compile_oracle_fixture(&row.to_string(), &ruleset).unwrap();
    crate::compile_catalog(
        &ruleset,
        vec![compiled],
        None,
        crate::CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap()
    .catalog
}

fn text(catalog: &DefinitionCatalog) -> Option<String> {
    let report = crate::RulesTextRenderer::new(catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    report
        .is_complete()
        .then(|| report.plain_text(catalog).unwrap())
}

fn program(catalog: &mut DefinitionCatalog, kind: AbilityKind) -> &mut Program {
    let id = catalog
        .abilities
        .iter()
        .find(|a| a.kind == kind)
        .unwrap()
        .programs
        .resolution
        .unwrap();
    &mut catalog.programs[usize::try_from(id.index()).unwrap()]
}

#[test]
fn marked_land_accepts_typed_operands_and_renamed_consumers() {
    for (counter, land) in [
        (CounterKind::Mire, "Swamp"),
        (CounterKind::Charge, "Forest"),
        (CounterKind::Ice, "Island"),
    ] {
        for renamed in [false, true] {
            let row = source(counter, land, renamed);
            assert_eq!(text(&catalog(&row)).as_deref(), row["oracle_text"].as_str());
        }
    }
}

#[test]
fn marked_land_rejects_inconsistent_source_operands() {
    // A land-type mismatch is visible only after the independently lowered
    // target and action have been linked in the catalog.
    let mut row = source(CounterKind::Mire, "Swamp", false);
    row["oracle_text"] = row["oracle_text"]
        .as_str()
        .unwrap()
        .replace("non-Swamp", "non-Forest")
        .into();
    let rules = crate::default_ruleset().unwrap();
    if let Ok(card) = crate::compile_oracle_fixture(&row.to_string(), &rules) {
        assert!(
            crate::compile_catalog(
                &rules,
                vec![card],
                None,
                crate::CatalogRulesTextPolicy::RequireComplete
            )
            .is_err()
        );
    }
    let original = source(CounterKind::Mire, "Swamp", false);
    for (from, to) in [
        ("it has a mire", "it has a charge"),
        ("that a mire counter has", "that a charge counter has"),
        ("mire", "unknown"),
    ] {
        let mut row = original.clone();
        row["oracle_text"] = row["oracle_text"]
            .as_str()
            .unwrap()
            .replace(from, to)
            .into();
        assert!(
            crate::compile_oracle_fixture(&row.to_string(), &crate::default_ruleset().unwrap())
                .is_err(),
            "{from}"
        );
    }
    // A cleanup finds only the lands that the marking ability records.
    let mut row = original.clone();
    let cleanup = row["oracle_text"]
        .as_str()
        .unwrap()
        .split_once('\n')
        .unwrap()
        .1
        .to_owned();
    row["oracle_text"] = cleanup.into();
    assert!(
        crate::compile_oracle_fixture(&row.to_string(), &rules).is_err(),
        "cleanup without a mark"
    );
}

#[test]
fn marked_land_catalog_rejects_invalid_tags_and_register_wiring() {
    let original = catalog(&source(CounterKind::Mire, "Swamp", false));
    for kind in [AbilityKind::Activated, AbilityKind::Triggered] {
        for tag in [-1, 0, 256, i64::MAX] {
            let mut changed = original.clone();
            let offset = usize::from(kind == AbilityKind::Activated);
            let Operation::ConstInt { value, .. } =
                &mut program(&mut changed, kind).operations[offset]
            else {
                panic!("counter");
            };
            *value = tag;
            assert!(
                vizier_content_magic::validate_catalog(
                    &changed,
                    &crate::default_ruleset().unwrap()
                )
                .is_err()
            );
        }
    }
    for mutation in 0..4 {
        let mut changed = original.clone();
        let p = program(&mut changed, AbilityKind::Activated);
        match mutation {
            0 => {
                let Operation::ApplyAction { inputs, .. } = &mut p.operations[3] else {
                    panic!("action");
                };
                inputs.swap(1, 2);
            }
            1 => p.operations.insert(4, p.operations[3].clone()),
            2 => {
                let Operation::ValidateTarget { target_spec, .. } = &mut p.operations[0] else {
                    panic!("target");
                };
                *target_spec = 2;
            }
            3 => {
                let Operation::ConstInt { value, .. } = &mut p.operations[2] else {
                    panic!("land type");
                };
                *value = 3;
            }
            _ => unreachable!(),
        }
        crate::default_ruleset().unwrap().verify(p).unwrap();
        assert!(
            vizier_content_magic::validate_catalog(&changed, &crate::default_ruleset().unwrap())
                .is_err(),
            "mutation {mutation}"
        );
    }
}

#[test]
fn marked_land_catalog_rejects_unmatched_metadata() {
    let original = catalog(&source(CounterKind::Mire, "Swamp", false));
    for mutation in 0..6 {
        let mut changed = original.clone();
        let a = changed
            .abilities
            .iter_mut()
            .find(|a| a.kind == AbilityKind::Activated)
            .unwrap();
        match mutation {
            0 => a.targets[0].minimum = 0,
            1 => a.targets[0].predicate = crate::TargetPredicate::Any,
            2 => a.activation.as_mut().unwrap().timing = crate::ActivationTiming::Any,
            3 => a.programs.condition = a.programs.resolution,
            4 => a.activation.as_mut().unwrap().authority = crate::ActivationAuthority::AnyPlayer,
            5 => {
                let trigger = changed
                    .abilities
                    .iter_mut()
                    .find(|a| a.kind == AbilityKind::Triggered)
                    .unwrap()
                    .trigger
                    .as_mut()
                    .unwrap();
                trigger.to_zone = Some(crate::AbilityZone::Exile);
            }
            _ => unreachable!(),
        }
        assert!(
            vizier_content_magic::validate_catalog(&changed, &crate::default_ruleset().unwrap())
                .is_err(),
            "metadata {mutation}"
        );
    }
}

#[test]
fn marked_land_compatibility_hash_and_artifact_round_trips() {
    let mut hashes = std::collections::BTreeSet::new();
    for (counter, land) in [
        (CounterKind::Mire, "Swamp"),
        (CounterKind::Charge, "Forest"),
        (CounterKind::Ice, "Island"),
    ] {
        let row = source(counter, land, false).to_string();
        let compiled =
            crate::compile_oracle_fixture(&row, &crate::default_ruleset().unwrap()).unwrap();
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&row, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        assert!(hashes.insert(pack.catalog.canonical_hash()));
    }
}
