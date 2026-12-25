//! Owned graphs must pass artifact-equivalent admission before source recording.
use crate::{
    CatalogCompilationError, CatalogRulesTextPolicy, CompiledCard, compile_catalog, default_ruleset,
};

fn card() -> CompiledCard {
    crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000329","name":"Admission probe","layout":"normal","mana_cost":"{U}","type_line":"Sorcery","oracle_text":"Draw a card."}"#,
        &default_ruleset().unwrap(),
    ).unwrap()
}

// Origin-free input keeps these tests focused on runtime program admission.
fn structured_card() -> CompiledCard {
    let oracle = card().abilities.remove(0);
    let source = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000000329", "name":"Admission probe",
        "layout":"normal", "type_line":"Sorcery",
    }))
    .unwrap();
    let mut compiled = crate::compile_structured_card(
        source,
        &[crate::StructuredAbility {
            face_index: 0,
            ordinal: 0,
            ast: oracle.ast,
        }],
        &default_ruleset().unwrap(),
    )
    .unwrap();
    // Reuse the canonical renderer tags and display without claiming a
    // parsed origin.
    compiled.abilities[0].syntax_form = oracle.syntax_form;
    compiled.abilities[0].mechanic_id = oracle.mechanic_id;
    compiled.abilities[0].display = oracle.display;
    compile_catalog(
        &default_ruleset().unwrap(),
        vec![compiled.clone()],
        None,
        CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    compiled
}

#[test]
fn compiled_catalogs_refuse_invalid_programs_even_for_synthetic_overlays() {
    let rules = default_ruleset().unwrap();
    for policy in [
        CatalogRulesTextPolicy::RequireComplete,
        CatalogRulesTextPolicy::AllowSyntheticOverlay,
    ] {
        let mut invalid = structured_card();
        invalid.abilities[0].program.version = u16::MAX;
        assert!(matches!(
            compile_catalog(&rules, vec![invalid], None, policy),
            Err(CatalogCompilationError::Admission(
                crate::ArtifactError::Ruleset(_)
            ))
        ));
    }
}

#[test]
fn owned_catalog_admission_rejects_structural_corruption_under_both_text_policies() {
    let rules = default_ruleset().unwrap();
    let compiled = compile_catalog(
        &rules,
        vec![card()],
        None,
        CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    for mutation in 0..5 {
        let mut invalid = compiled.catalog.clone();
        match mutation {
            0 => invalid.cards[0].printing = crate::PrintingId::from_index(u32::MAX),
            1 => invalid.cards[0].default_face = crate::FaceDefId::from_index(u32::MAX),
            2 => invalid.faces[0].mana_cost = crate::CostExprId::from_index(u32::MAX),
            3 => invalid.faces[0].id = crate::FaceDefId::from_index(1),
            4 => {
                invalid.abilities[0].programs.resolution =
                    Some(crate::ProgramId::from_index(u32::MAX));
            }
            _ => unreachable!(),
        }
        for policy in [
            CatalogRulesTextPolicy::RequireComplete,
            CatalogRulesTextPolicy::AllowSyntheticOverlay,
        ] {
            assert_eq!(
                vizier_content_magic::validate_catalog_with_policy(
                    &invalid,
                    &compiled.ruleset,
                    policy
                ),
                Err(crate::ArtifactError::InvalidReference),
                "mutation {mutation}"
            );
        }
    }
}

#[test]
fn owned_catalog_admission_refuses_stale_indexes_until_they_are_rebuilt() {
    let rules = default_ruleset().unwrap();
    let mut compiled = compile_catalog(
        &rules,
        vec![card()],
        None,
        CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    let previous = compiled.catalog.cards[0].oracle_id.clone();
    let replacement = "00000000-0000-4000-8000-000000000330";
    compiled.catalog.cards[0].oracle_id = replacement.into();
    assert!(compiled.catalog.id_for_oracle(&previous).is_some());
    assert_eq!(
        vizier_content_magic::validate_catalog(&compiled.catalog, &compiled.ruleset),
        Err(crate::ArtifactError::InvalidReference)
    );
    let repaired = crate::CatalogAssembler::from_catalog(compiled.catalog)
        .finish()
        .unwrap();
    assert!(repaired.id_for_oracle(&previous).is_none());
    assert_eq!(
        repaired.id_for_oracle(replacement),
        Some(repaired.cards[0].id)
    );
    vizier_content_magic::validate_catalog(&repaired, &compiled.ruleset).unwrap();
}

#[test]
fn appended_catalogs_preserve_parent_ids_and_validate_sources() {
    let rules = default_ruleset().unwrap();
    let parent = compile_catalog(
        &rules,
        vec![card()],
        None,
        CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    let addition = crate::compiler::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000331","name":"Append probe","layout":"normal","mana_cost":"{U}","type_line":"Creature — Bird","oracle_text":"Flying\nDevoid","keywords":["Flying","Devoid"],"power":"1","toughness":"1"}"#,
        &rules,
    ).unwrap();
    let extended =
        crate::extend_catalog(&parent.catalog, &parent.ruleset, vec![addition.clone()]).unwrap();
    assert_eq!(extended.catalog.cards.len(), 2);
    assert_eq!(
        extended
            .catalog
            .id_for_oracle(&parent.catalog.cards[0].oracle_id),
        Some(parent.catalog.cards[0].id)
    );
    let mut missing = addition;
    missing.card.keywords.clear();
    assert!(matches!(
        crate::extend_catalog(&parent.catalog, &parent.ruleset, vec![missing]),
        Err(CatalogCompilationError::Compilation(coverage))
            if coverage.diagnostics.iter().any(|error| error.reason == crate::UnsupportedReason::InvalidSource)
    ));
}

/// Rule 111.11: a new card can name a card that the parent already holds.
/// That card gives the token its definition and gets no second row.
#[test]
fn an_appended_card_names_a_card_of_the_parent_for_its_token() {
    let rules = default_ruleset().unwrap();
    let named = crate::compiler::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000333","name":"Tarmogoyf","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Lhurgoyf","oracle_text":"","keywords":[],"power":"2","toughness":"2"}"#,
        &rules,
    )
    .unwrap();
    let parent = compile_catalog(
        &rules,
        vec![named.clone()],
        None,
        CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    let maker = crate::compiler::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000332","name":"Token probe","layout":"normal","mana_cost":"{G}","type_line":"Creature — Elf","oracle_text":"Whenever this creature attacks, create a Tarmogoyf token.","keywords":[],"power":"1","toughness":"1"}"#,
        &rules,
    )
    .unwrap();
    assert_eq!(
        maker.named_token_dependencies().collect::<Vec<_>>(),
        ["Tarmogoyf"]
    );
    let extended = crate::extend_catalog(
        &parent.catalog,
        &parent.ruleset,
        vec![maker.clone(), named.clone()],
    )
    .unwrap();
    assert_eq!(extended.catalog.cards.len(), 2);
    assert_eq!(extended.catalog.tokens.len(), 1);
    assert_eq!(
        extended.catalog.tokens[0].power,
        Some(crate::NumberExpr::Constant(2))
    );
    assert!(crate::extend_catalog(&parent.catalog, &parent.ruleset, vec![maker]).is_err());
    assert!(crate::extend_catalog(&parent.catalog, &parent.ruleset, vec![named]).is_err());
}

#[test]
fn appended_catalogs_admit_both_parent_and_new_programs() {
    let rules = default_ruleset().unwrap();
    let empty = compile_catalog(
        &rules,
        vec![],
        None,
        CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    let mut invalid = structured_card();
    invalid.abilities[0].program.version = u16::MAX;
    assert!(matches!(
        crate::extend_catalog(&empty.catalog, &empty.ruleset, vec![invalid]),
        Err(CatalogCompilationError::Admission(
            crate::ArtifactError::Ruleset(_)
        ))
    ));
    let mut parent = compile_catalog(
        &rules,
        vec![card()],
        None,
        CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    parent.catalog.cards[0].default_face = crate::FaceDefId::from_index(u32::MAX);
    assert!(crate::extend_catalog(&parent.catalog, &parent.ruleset, vec![]).is_err());
}

#[test]
fn dungeon_room_admission_keeps_source_subject_and_exact_room_identity() {
    let rules = default_ruleset().unwrap();
    // Per-card promotion starts at the frozen stable base and must include
    // all printed diagram dependencies in its independent source receipts.
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000d099","name":"Generic Venture Receipt","layout":"normal","type_line":"Sorcery","oracle_text":"Venture into the dungeon."}"#;
    let venture = crate::compile_oracle_fixture(source, &rules).unwrap();
    let evidence = crate::draft_evidence(std::slice::from_ref(&venture)).unwrap();
    crate::promote_cards(vec![venture.clone()], &evidence).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).unwrap();
    let pack = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(pack.catalog.cards.len(), 4);
    assert_eq!(pack.catalog.dungeons.len(), 3);
    assert_eq!(pack.coverage.cards.len(), pack.catalog.cards.len());
    assert!(
        pack.coverage
            .cards
            .iter()
            .all(|card| card.status == crate::CoverageStatus::Verified)
    );
    assert_eq!(pack.manifest.evidence_hash, evidence.canonical_hash());
    let room = pack
        .catalog
        .dungeons
        .values()
        .flat_map(vizier_content_magic::dungeon::DungeonDefinition::rooms)
        .find(|room| {
            let ability = pack.catalog.ability(room.ability).unwrap();
            ability
                .programs
                .resolution
                .and_then(|id| pack.catalog.program(id))
                .is_some_and(|program| {
                    program.operations.iter().any(|op| {
                        matches!(
                            op,
                            vizier_rules::Operation::ProposeEvent {
                                kind: vizier_rules::ProposalKind::Draw,
                                ..
                            }
                        )
                    })
                })
        })
        .expect("the printed diagrams contain an ordinary draw room");
    let mut catalog = pack.catalog.clone();
    let mut ordinary = catalog.ability(room.ability).unwrap().clone();
    ordinary.id = crate::AbilityDefId::from_index(u32::try_from(catalog.abilities.len()).unwrap());
    let trigger = ordinary.trigger.as_mut().unwrap();
    trigger.event = crate::TriggerEventKind::StepOrPhase;
    trigger.step = Some(crate::TriggerStep::Upkeep);
    let ordinary_id = ordinary.id;
    catalog.abilities.push(ordinary);
    let face = catalog.face(catalog.cards[0].default_face).unwrap();
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_current(face.name, &[room.ability, ordinary_id], &[], &[]);
    assert!(report.is_complete(), "{report:?}");

    let source = crate::compiler_dungeon::BUNDLED_SOURCES
        .lines()
        .next()
        .unwrap();
    let compiled = compile_catalog(
        &rules,
        vec![crate::compiler_dungeon::compile_bundled_source(source, &rules).unwrap()],
        None,
        CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    let dungeon = compiled.catalog.dungeons.values().next().unwrap();
    let ability = dungeon.rooms().next().unwrap().ability;
    let trigger = compiled
        .catalog
        .ability(ability)
        .unwrap()
        .trigger
        .as_ref()
        .unwrap();
    assert_eq!(trigger.subject, crate::TriggerSubject::Source);
    for policy in [
        CatalogRulesTextPolicy::RequireComplete,
        CatalogRulesTextPolicy::AllowSyntheticOverlay,
    ] {
        vizier_content_magic::validate_catalog_with_policy(
            &compiled.catalog,
            &compiled.ruleset,
            policy,
        )
        .unwrap();
        let mut forged = compiled.catalog.clone();
        forged.abilities[ability.index() as usize]
            .trigger
            .as_mut()
            .unwrap()
            .event = crate::TriggerEventKind::DungeonRoomEntered(
            vizier_content_magic::dungeon::DungeonRoomId(u16::MAX),
        );
        assert!(
            vizier_content_magic::validate_catalog_with_policy(&forged, &compiled.ruleset, policy)
                .is_err()
        );
        let mut orphaned = compiled.catalog.clone();
        orphaned.dungeons.clear();
        assert!(
            vizier_content_magic::validate_catalog_with_policy(
                &orphaned,
                &compiled.ruleset,
                policy
            )
            .is_err()
        );
    }
}

#[test]
fn appended_venture_overlays_keep_diagram_dependencies_and_parent_ids() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000d100","name":"Generic Appended Venture","layout":"normal","type_line":"Sorcery","oracle_text":"Venture into the dungeon."}"#;
    let (compiler, parent) = crate::CatalogCompiler::prepare(vec![crate::CardCompilerInput::Oracle(
        serde_json::from_str(r#"{"oracle_id":"00000000-0000-4000-8000-000000000329","name":"Generic Parent","layout":"normal","type_line":"Sorcery","oracle_text":"Draw a card."}"#).unwrap(),
    )]).unwrap();
    let venture = crate::compile_oracle_fixture(source, &parent.ruleset).unwrap();
    let appended = crate::extend_catalog(&parent.catalog, &parent.ruleset, vec![venture]).unwrap();
    assert!(appended.catalog.extends_without_relinking(&parent.catalog));
    assert_eq!(appended.catalog.cards.len(), 5);
    assert_eq!(appended.catalog.dungeons.len(), 3);
    let input = crate::CardCompilerInput::Oracle(serde_json::from_str(source).unwrap());
    let named = Some(vizier_core::Hash256([3; 32]));
    let overlay = compiler
        .extend_or_compile(vec![input.clone()], named)
        .unwrap();
    assert!(overlay.catalog.extends_without_relinking(&parent.catalog));
    assert_eq!(overlay.catalog.dungeons.len(), 3);
    let relinked = compiler.compile(vec![input], named).unwrap();
    assert_eq!(overlay.canonical_hash, relinked.canonical_hash);
    assert_eq!(overlay.ruleset.hash(), relinked.ruleset.hash());
    let next_source = source
        .replace("d100", "d101")
        .replace("Generic Appended Venture", "Generic Repeated Venture");
    let next = crate::compile_oracle_fixture(&next_source, &appended.ruleset).unwrap();
    let repeated = crate::extend_catalog(&appended.catalog, &appended.ruleset, vec![next]).unwrap();
    assert!(
        repeated
            .catalog
            .extends_without_relinking(&appended.catalog)
    );
    assert_eq!(repeated.catalog.cards.len(), 6);
    assert_eq!(repeated.catalog.dungeons.len(), 3);
}

fn admitted_overlay() -> (
    vizier_content_magic::AdmittedCatalog,
    crate::CompiledCatalog,
) {
    let rules = default_ruleset().unwrap();
    let base = compile_catalog(
        &rules,
        vec![card()],
        None,
        CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    let admitted =
        vizier_content_magic::AdmittedCatalog::new(&base.catalog, &base.ruleset).unwrap();
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000000332", "name":"Overlay probe",
        "layout":"normal", "mana_cost":"{U}", "type_line":"Sorcery", "oracle_text":"Draw a card."
    }))
    .unwrap();
    let inputs = [crate::CardCompilerInput::Oracle(source)];
    let actual =
        crate::CatalogCompiler::append_to_admitted_catalog(&admitted, &inputs, None).unwrap();
    let expected = crate::CatalogCompiler::append_to_catalog(
        admitted.catalog(),
        admitted.ruleset(),
        &inputs,
        None,
    )
    .unwrap();
    assert_eq!(actual.catalog, expected.catalog);
    assert_eq!(actual.ruleset, expected.ruleset);
    assert_eq!(actual.canonical_hash, expected.canonical_hash);
    assert_eq!(actual.frame_syntax, expected.frame_syntax);
    assert_eq!(actual.ability_syntax, expected.ability_syntax);
    assert_eq!(actual.syntax_evidence, expected.syntax_evidence);
    (admitted, actual)
}

#[test]
fn admitted_overlays_match_full_compilation_and_refusal_order() {
    let (parent, child) = admitted_overlay();
    let first_new_ability = parent.catalog().abilities.len();
    let first_new_program = parent.catalog().programs.len();
    for mutation in 0..9 {
        let mut candidate = child.catalog.clone();
        match mutation {
            0 => {}
            1 => candidate.programs[first_new_program].version = u16::MAX,
            2 => {
                candidate.abilities[first_new_ability].programs.resolution =
                    Some(crate::ProgramId::from_index(u32::MAX));
            }
            3 => {
                candidate.faces[parent.catalog().faces.len()].mana_cost =
                    crate::CostExprId::from_index(u32::MAX);
            }
            4 => candidate.programs[0].version = u16::MAX,
            5 => candidate.cards[0].oracle_id = "changed-prefix".into(),
            6 => candidate.abilities[first_new_ability].owner = candidate.abilities[0].owner,
            7 => candidate.abilities[first_new_ability].kind = crate::AbilityKind::Static,
            8 => {
                candidate.abilities[0].kind = crate::AbilityKind::Static;
                candidate.programs[first_new_program].version = u16::MAX;
            }
            _ => unreachable!(),
        }
        for policy in [
            CatalogRulesTextPolicy::RequireComplete,
            CatalogRulesTextPolicy::AllowSyntheticOverlay,
        ] {
            let expected = vizier_content_magic::validate_catalog_with_policy(
                &candidate,
                &child.ruleset,
                policy,
            );
            if mutation != 0 {
                assert!(expected.is_err(), "mutation {mutation}");
            }
            assert_eq!(
                parent.validate_extension(&candidate, &child.ruleset, policy),
                expected,
                "mutation {mutation}"
            );
        }
    }
}

#[test]
fn admitted_base_is_immutable_and_changed_verifier_is_rechecked() {
    let (parent, child) = admitted_overlay();
    let mut changed = parent.catalog().clone();
    changed.programs[0].version = u16::MAX;
    assert!(vizier_content_magic::AdmittedCatalog::new(&changed, parent.ruleset()).is_err());
    assert!(
        parent
            .validate_extension(
                &child.catalog,
                &child.ruleset,
                CatalogRulesTextPolicy::AllowSyntheticOverlay
            )
            .is_ok()
    );
    let reduced = vizier_rules::RulesetBuilder::default().freeze().unwrap();
    assert_eq!(
        parent.validate_extension(
            &child.catalog,
            &reduced,
            CatalogRulesTextPolicy::AllowSyntheticOverlay
        ),
        vizier_content_magic::validate_catalog_with_policy(
            &child.catalog,
            &reduced,
            CatalogRulesTextPolicy::AllowSyntheticOverlay
        )
    );
}

#[test]
fn appending_a_link_sibling_revalidates_the_old_owner_first() {
    let rules = default_ruleset().unwrap();
    let mut base = compile_catalog(
        &rules,
        vec![card()],
        None,
        CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    let reference = base.catalog.abilities[0].id;
    base.catalog.abilities[0].link = Some(crate::AbilityLink {
        group: 0,
        role: crate::AbilityLinkRole::LinkedReference,
    });
    let mut pair = base.catalog.abilities[0].clone();
    pair.id = crate::AbilityDefId::from_index(1);
    pair.ordinal = 1;
    pair.link.as_mut().unwrap().role = crate::AbilityLinkRole::Pair;
    base.catalog.abilities.push(pair);
    let catalog = crate::CatalogAssembler::from_catalog(base.catalog)
        .finish()
        .unwrap();
    let parent = vizier_content_magic::AdmittedCatalog::new(&catalog, &base.ruleset).unwrap();
    let mut changed = catalog;
    let mut duplicate_reference = changed.abilities[0].clone();
    duplicate_reference.id = crate::AbilityDefId::from_index(2);
    duplicate_reference.ordinal = 2;
    changed.abilities.push(duplicate_reference);
    let changed = crate::CatalogAssembler::from_catalog(changed)
        .finish()
        .unwrap();
    let policy = CatalogRulesTextPolicy::AllowSyntheticOverlay;
    let expected =
        vizier_content_magic::validate_catalog_with_policy(&changed, &base.ruleset, policy);
    assert_eq!(
        expected,
        Err(crate::ArtifactError::InvalidAbilityShape(reference.index()))
    );
    assert_eq!(
        parent.validate_extension(&changed, &base.ruleset, policy),
        expected
    );
}
