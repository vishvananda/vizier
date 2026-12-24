#[path = "compiler_attached_aura_catalog_tests.rs"]
mod attached_aura_catalog_tests;

use vizier_rules::{ActionKind, Operation, Program, Register, ValueType};

use crate::{AbilityDefinition, AbilityKind, AbilityZone, DefinitionCatalog};

fn source(colors: &str) -> serde_json::Value {
    let mut row = include_str!("../../../fixtures/cards/sets/ICE/candidates.jsonl")
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .find(|row| row["name"] == "Word of Undoing")
        .unwrap();
    row["oracle_text"] = row["oracle_text"]
        .as_str()
        .unwrap()
        .replace("white", colors)
        .into();
    row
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

fn spell(catalog: &mut DefinitionCatalog) -> &mut AbilityDefinition {
    catalog
        .abilities
        .iter_mut()
        .find(|a| a.kind == AbilityKind::Spell)
        .unwrap()
}

fn resolution(catalog: &mut DefinitionCatalog) -> &mut Program {
    let id = spell(catalog).programs.resolution.unwrap();
    &mut catalog.programs[usize::try_from(id.index()).unwrap()]
}

fn text(catalog: &DefinitionCatalog) -> Option<String> {
    let report = crate::RulesTextRenderer::new(catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    report
        .is_complete()
        .then(|| report.plain_text(catalog).unwrap())
}

#[test]
fn aura_return_accepts_colors_and_renamed_consumers() {
    attached_tap_destroy_preserves_land_subject_with_subtype_enchant();
    for colors in ["white", "blue", "red", "white or blue", "colorless"] {
        for renamed in [false, true] {
            let mut row = source(colors);
            if renamed {
                row["name"] = "Generic Aura Return".into();
            }
            assert_eq!(text(&catalog(&row)).as_deref(), row["oracle_text"].as_str());
        }
    }
}

#[test]
fn aura_return_rejects_invalid_colors_and_keeps_the_controller() {
    let ruleset = crate::default_ruleset().unwrap();
    for colors in ["purple", "white or white", "white and blue", ""] {
        assert!(
            crate::compile_oracle_fixture(&source(colors).to_string(), &ruleset).is_err(),
            "{colors}"
        );
    }
    let mut row = source("white");
    row["oracle_text"] = row["oracle_text"]
        .as_str()
        .unwrap()
        .replace("you own", "you control")
        .into();
    assert_eq!(text(&catalog(&row)).as_deref(), row["oracle_text"].as_str());
}

// A node ability normally renders its attributed display. Remove it here to
// exercise the independent program decoder, including its refusal paths.
fn program_catalog() -> DefinitionCatalog {
    let rules = crate::default_ruleset().unwrap();
    let mut card = crate::compile_oracle_fixture(&source("white").to_string(), &rules).unwrap();
    let ability = &mut card.abilities[0];
    ability.display = None;
    "zone.return_target_and_white_auras_to_hands".clone_into(&mut ability.mechanic_id);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let original = crate::build_catalog(vec![card], &linked).unwrap();
    assert_eq!(
        text(&original).as_deref(),
        source("white")["oracle_text"].as_str()
    );
    original
}

#[test]
fn aura_return_renderer_reads_mask_and_rejects_invalid_masks() {
    let original = program_catalog();
    for (mask, expected) in [
        (1, Some("white")),
        (2, Some("blue")),
        (3, Some("white or blue")),
        (0, None),
        (-1, None),
        (32, None),
        (256, None),
    ] {
        let mut changed = original.clone();
        let Operation::ConstInt { value, .. } = &mut resolution(&mut changed).operations[1] else {
            panic!("mask");
        };
        *value = mask;
        crate::default_ruleset()
            .unwrap()
            .verify(resolution(&mut changed))
            .unwrap();
        assert_eq!(
            text(&changed),
            expected.map(|colors| source(colors)["oracle_text"].as_str().unwrap().to_owned())
        );
    }
}

#[test]
fn aura_return_renderer_rejects_different_program_wiring() {
    attached_aura_catalog_tests::attached_source_return_refuses_changed_contracts();
    attached_aura_catalog_tests::attached_animation_refuses_extra_operations();
    let original = program_catalog();
    for mutation in 0..4 {
        let mut changed = original.clone();
        let program = resolution(&mut changed);
        match mutation {
            0 => {
                let other = Register::new(3, ValueType::Player);
                program.parameters.push(other);
                let Operation::ApplyAction { inputs, .. } = &mut program.operations[2] else {
                    panic!("action");
                };
                inputs[1] = other;
            }
            1 => {
                let other = Register::new(3, ValueType::Target);
                program.parameters.push(other);
                let Operation::ApplyAction { inputs, .. } = &mut program.operations[2] else {
                    panic!("action");
                };
                inputs[0] = other;
            }
            2 => {
                program.operations.insert(3, program.operations[2].clone());
            }
            3 => {
                let Operation::ValidateTarget { target_spec, .. } = &mut program.operations[0]
                else {
                    panic!("validation");
                };
                *target_spec = 2;
            }
            _ => unreachable!(),
        }
        crate::default_ruleset().unwrap().verify(program).unwrap();
        assert!(text(&changed).is_none(), "mutation {mutation}");
    }
}

type AbilityMutation = (&'static str, fn(&mut AbilityDefinition));

#[test]
fn aura_return_renderer_rejects_unmatched_target_and_staging_metadata() {
    let mutations: &[AbilityMutation] = &[
        ("optional target", |a| a.targets[0].minimum = 0),
        ("extra target", |a| a.targets[0].maximum = 2),
        ("repeated target", |a| a.targets[0].distinct = false),
        ("any target", |a| {
            a.targets[0].predicate = crate::TargetPredicate::Any;
        }),
        ("other chooser", |a| {
            a.targets[0].chooser =
                vizier_content_magic::TargetChooser::OpponentChosenByAbilityController;
        }),
        ("extra zone", |a| {
            a.active_zones.zones.push(AbilityZone::Graveyard);
        }),
        ("extra trait", |a| {
            a.traits.insert(crate::AbilityTrait::OptionalResolution);
        }),
        ("extra program", |a| {
            a.programs.condition = a.programs.resolution;
        }),
    ];
    let original = program_catalog();
    for (label, mutate) in mutations {
        let mut changed = original.clone();
        mutate(spell(&mut changed));
        assert!(text(&changed).is_none(), "{label}");
    }
}

#[test]
fn aura_return_compatibility_hash_and_artifact_round_trips() {
    attached_aura_catalog_tests::assigned_aura_catalogs_render();
    attached_aura_catalog_tests::attached_characteristics_render_from_typed_values();
    let mut hashes = std::collections::BTreeSet::new();
    for colors in ["white", "blue", "white or blue"] {
        let source = source(colors).to_string();
        let card =
            crate::compile_oracle_fixture(&source, &crate::default_ruleset().unwrap()).unwrap();
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        assert!(hashes.insert(pack.catalog.canonical_hash()));
        assert!(
            pack.catalog
                .programs
                .iter()
                .any(|p| p.operations.iter().any(|op| matches!(
                    op,
                    Operation::ApplyAction {
                        kind: ActionKind::ReturnTargetAndOwnedAurasToOwnersHands,
                        ..
                    }
                )))
        );
    }
}

fn attached_tap_destroy_preserves_land_subject_with_subtype_enchant() {
    for enchant in ["Enchant Swamp", "Enchant land"] {
        let oracle = format!("{enchant}\nWhen enchanted land becomes tapped, destroy it.");
        let row = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000ae02",
            "name": "Generic Tap Destruction Aura",
            "layout": "normal",
            "type_line": "Enchantment — Aura",
            "oracle_text": oracle,
            "keywords": ["Enchant"]
        });
        let original = catalog(&row);
        assert_eq!(text(&original).as_deref(), Some(oracle.as_str()));
        let ruleset = crate::default_ruleset().unwrap();
        let compiled = crate::compile_oracle_fixture(&row.to_string(), &ruleset).unwrap();
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&row.to_string(), &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        assert_eq!(text(&loaded.catalog).as_deref(), Some(oracle.as_str()));
    }
}
