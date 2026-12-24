use super::*;
use crate::compile_json_line;
use vizier_content_magic::{ReminderPolicy, RulesTextRenderer};

fn input(oracle_id: &str, name: &str, text: &str) -> CardCompilerInput {
    CardCompilerInput::Oracle(
        serde_json::from_value(serde_json::json!({
            "oracle_id": oracle_id, "name": name, "layout": "normal",
            "mana_cost": "{R}", "type_line": "Instant", "oracle_text": text,
        }))
        .unwrap(),
    )
}

const BASE: &str = "00000000-0000-4000-8000-000000000329";
const OVERLAY: &str = "00000000-0000-4000-8000-000000000330";

fn adventure_self_reference_uses_spell_faces_name() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000716",
        "name": "Generic Guardian // Generic Crystal",
        "layout": "adventure",
        "keywords": ["Flying"],
        "card_faces": [
            {"name": "Generic Guardian", "mana_cost": "{2}{R}",
             "type_line": "Creature — Dragon", "power": "2", "toughness": "3",
             "oracle_text": "Flying"},
            {"name": "Generic Crystal", "mana_cost": "{R}",
             "type_line": "Sorcery — Adventure",
             "oracle_text": "Generic Crystal deals 4 damage divided as you choose among any number of targets. (Then exile this card. You may cast the creature later from exile.)"}
        ]
    });
    let (_, compiled) = CatalogCompiler::prepare(vec![CardCompilerInput::Oracle(
        serde_json::from_value(source.clone()).unwrap(),
    )])
    .unwrap();
    let catalog = &compiled.catalog;
    let card = &catalog.cards[0];
    assert_eq!(catalog.face(card.faces[0]).unwrap().keywords.len(), 1);
    assert!(catalog.face(card.faces[1]).unwrap().keywords.is_empty());
    let cards = vec![
        crate::compile_json_line(&source.to_string(), &crate::default_ruleset().unwrap()).unwrap(),
    ];
    let evidence = crate::draft_evidence(&cards).unwrap();
    let bytes = crate::compile_cardpack_artifact(&source.to_string(), &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(loaded.catalog, *catalog);
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    let rendered = RulesTextRenderer::new(catalog, ReminderPolicy::Standard).render_card(card.id);
    assert!(rendered.errors.is_empty(), "{:?}", rendered.errors);
    let text = rendered.plain_text(catalog).unwrap();
    assert!(text.contains("Flying"), "{text}");
    assert!(
        text.contains(
            "Generic Crystal deals 4 damage divided as you choose among any number of targets."
        ),
        "{text}"
    );
    assert!(
        text.contains("Then exile this card. You may cast the creature later from exile."),
        "{text}"
    );
    assert!(!text.contains(" // "), "{text}");
    // Rendering the adventure alone must use the same self-reference owner.
    let adventure =
        RulesTextRenderer::new(catalog, ReminderPolicy::None).render_face(card.id, card.faces[1]);
    assert!(adventure.errors.is_empty(), "{:?}", adventure.errors);
    let text = adventure.plain_text(catalog).unwrap();
    assert_eq!(
        text,
        "Generic Crystal deals 4 damage divided as you choose among any number of targets."
    );
    let adventure = RulesTextRenderer::new(catalog, ReminderPolicy::Standard)
        .render_face(card.id, card.faces[1]);
    assert!(adventure.errors.is_empty(), "{:?}", adventure.errors);
    assert_eq!(
        adventure.plain_text(catalog).unwrap(),
        format!("{text} (Then exile this card. You may cast the creature later from exile.)")
    );
}

#[test]
fn extended_overlays_keep_every_base_id_and_the_relinked_overlay_hash() {
    let base_input = input(
        BASE,
        "Generic Base",
        "Generic Base deals 1 damage to any target.",
    );
    let overlay = input(
        OVERLAY,
        "Generic Overlay",
        "Generic Overlay deals 3 damage to any target.",
    );
    let (compiler, base) = CatalogCompiler::prepare(vec![base_input]).unwrap();
    let named = Some(Hash256([7; 32]));
    let extended = compiler
        .extend_or_compile(vec![overlay.clone()], named)
        .unwrap();
    assert!(extended.catalog.extends_without_relinking(&base.catalog));
    assert_eq!(extended.catalog.cards.len(), base.catalog.cards.len() + 1);
    assert!(extended.catalog.id_for_name("Generic Overlay").is_some());
    assert_eq!(
        extended.catalog.id_for_name("Generic Base"),
        base.catalog.id_for_name("Generic Base")
    );
    // The same canonical identity and ruleset `compile` gives the overlay, so a pack does not depend on the path.
    let relinked = compiler.compile(vec![overlay], named).unwrap();
    assert_eq!(extended.canonical_hash, relinked.canonical_hash);
    assert_eq!(extended.ruleset.hash(), relinked.ruleset.hash());
    // An empty overlay is the base, through either entry.
    let empty = compiler.extend_or_compile(Vec::new(), None).unwrap();
    assert_eq!(empty.canonical_hash, base.canonical_hash);
    assert_eq!(
        compiler
            .compile_cards(Vec::new(), None)
            .unwrap()
            .canonical_hash,
        base.canonical_hash
    );
}

#[test]
fn overlay_catalogs_preserve_base_and_combined_input_identities() {
    crate::compiler_prepare::tests::validates_prepare_spell_role_from_layout();
    let base_input = input(
        BASE,
        "Generic Base",
        "Generic Base deals 1 damage to any target.",
    );
    let overlay = input(
        OVERLAY,
        "Generic Overlay",
        "Generic Overlay deals 3 damage to any target.",
    );
    let (compiler, base) = CatalogCompiler::prepare(vec![base_input.clone()]).unwrap();
    let combined = compiler.compile(vec![overlay.clone()], None).unwrap();
    let ruleset = default_ruleset().unwrap();
    let direct = compile_catalog(
        &ruleset,
        compile_inputs(vec![base_input.clone(), overlay.clone()], &ruleset).unwrap(),
        None,
        CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    assert_eq!(combined.catalog, direct.catalog);
    assert_eq!(combined.ruleset, direct.ruleset);
    assert_eq!(combined.canonical_hash, direct.canonical_hash);
    assert!(combined.catalog.id_for_oracle(BASE).is_some());
    assert!(combined.catalog.id_for_oracle(OVERLAY).is_some());
    let overlay_hash = Hash256([7; 32]);
    let supplied_identity = compiler.compile(vec![overlay], Some(overlay_hash)).unwrap();
    let mut expected = CanonicalHasher::new(b"vizier-cardpack-overlay-v1");
    expected.hash(base.canonical_hash);
    expected.hash(overlay_hash);
    assert_eq!(supplied_identity.canonical_hash, expected.finish());
    assert_eq!(supplied_identity.catalog, combined.catalog);
    let empty = compiler
        .compile(Vec::new(), Some(Hash256([9; 32])))
        .unwrap();
    assert_eq!(empty.catalog, base.catalog);
    assert_eq!(empty.ruleset, base.ruleset);
    assert_eq!(empty.canonical_hash, base.canonical_hash);
    assert!(matches!(
        compiler.compile(vec![base_input], None),
        Err(CatalogCompilationError::Catalog(_))
    ));
}

#[test]
fn catalog_compilation_keeps_synthetic_rendering_policy_explicit() {
    crate::compiler_gift::tests::gift_costs_and_riders_compile_through_oracle();
    crate::compiler_initiative::tests::entry_wordings_and_self_references_share_one_primitive_and_action();
    crate::compiler_initiative::tests::keyword_composition_renders_from_typed_ir_and_refuses_mutated_actions();
    crate::dungeon_sources_tests::assert_canonical_dungeon_sources();
    crate::compiler_venture::tests::assert_dungeon_contract();
    crate::source_dungeon::tests::assert_dungeon_contract();
    adventure_self_reference_uses_spell_faces_name();
    crate::compiler_kicker::tests::assert_kicker_contract();
    let ruleset = default_ruleset().unwrap();
    let CardCompilerInput::Oracle(mut source) = input(
        BASE,
        "Generic Base",
        "Generic Base deals 1 damage to any target.",
    ) else {
        unreachable!()
    };
    let oracle = CardCompilerInput::Oracle(source.clone())
        .compile(&ruleset)
        .unwrap();
    let structured = oracle
        .abilities
        .iter()
        .map(|ability| crate::StructuredAbility {
            face_index: ability.face_index,
            ordinal: ability.ordinal,
            ast: crate::ability_spec::spell_effects(
                vec![crate::ability_spec::one(crate::TargetSpecPredicate::Any)],
                vec![crate::EffectSpec::Primitive(
                    crate::EffectPrimitive::DealDamage {
                        kind: (),
                        amount: crate::NumberExpr::Constant(1),
                        recipient: crate::EffectRecipient::Target,
                    },
                )],
                None,
            ),
        })
        .collect::<Vec<_>>();
    // Synthetic typed edits must not retain a claim to printed Oracle syntax.
    source.oracle_text = None;
    let mut cards = vec![crate::compile_structured_card(source, &structured, &ruleset).unwrap()];
    cards[0].abilities[0].mechanic_id = "synthetic.unrendered_operation".to_owned();
    assert!(matches!(
        compile_catalog(
            &ruleset,
            cards.clone(),
            None,
            CatalogRulesTextPolicy::RequireComplete
        ),
        Err(CatalogCompilationError::RulesText(_))
    ));
    let overlay = compile_catalog(
        &ruleset,
        cards,
        None,
        CatalogRulesTextPolicy::AllowSyntheticOverlay,
    )
    .unwrap();
    assert!(validate_rules_text_coverage(&overlay.catalog).is_err());
    for program in &overlay.catalog.programs {
        overlay.ruleset.verify(program).unwrap();
    }
    let invalid = input(BASE, "Generic Base", "Unknown extra rules clause.");
    assert!(matches!(
        CatalogCompiler::prepare(vec![invalid]),
        Err(CatalogCompilationError::Compilation(_))
    ));

    let adventure = r#"{"oracle_id":"00000000-0000-4000-8000-000000000715","name":"Generic Guardian // Break the Relic","layout":"adventure","card_faces":[{"name":"Generic Guardian","mana_cost":"{2}{R}","type_line":"Creature — Human Knight","power":"2","toughness":"1"},{"name":"Break the Relic","mana_cost":"{R}","type_line":"Sorcery — Adventure","oracle_text":"Destroy target artifact. (Then exile this card. You may cast the creature later from exile.)"}]}"#;
    let compiled = compile_json_line(adventure, &ruleset).unwrap();
    assert_eq!(compiled.card.faces.len(), 2);
    assert_eq!(compiled.abilities.len(), 1);
    assert_eq!(compiled.abilities[0].face_index, 1);
    let source = serde_json::from_str(adventure).unwrap();
    let (_, catalog) = CatalogCompiler::prepare(vec![CardCompilerInput::Oracle(source)]).unwrap();
    let card = &catalog.catalog.cards[0];
    let rendered =
        RulesTextRenderer::new(&catalog.catalog, ReminderPolicy::None).render_card(card.id);
    assert!(rendered.errors.is_empty(), "{:?}", rendered.errors);
    assert!(
        rendered
            .plain_text(&catalog.catalog)
            .unwrap()
            .contains("Destroy target artifact.")
    );
    let malformed = adventure.replace("Sorcery — Adventure", "Sorcery");
    let error = compile_json_line(&malformed, &ruleset).unwrap_err();
    assert!(
        error
            .diagnostics
            .iter()
            .any(|entry| entry.detail.contains("Adventure or Omen subtype"))
    );
}

#[test]
fn finished_catalog_rebuilds_source_indexes_and_refuses_ambiguous_definitions() {
    let (_, base) = CatalogCompiler::prepare(vec![
        input(BASE, "First", "Draw a card."),
        input(OVERLAY, "Second", "Draw two cards."),
    ])
    .unwrap();
    let mut catalog = base.catalog;
    let id = catalog.cards[0].id;
    let renamed = "00000000-0000-4000-8000-000000000331";
    catalog.cards[0].oracle_id = renamed.to_owned();
    let finished = crate::CatalogAssembler::from_catalog(catalog)
        .finish()
        .unwrap();
    assert_eq!(finished.id_for_oracle(renamed), Some(id));
    assert_eq!(finished.id_for_oracle(BASE), None);
    assert!(finished.id_for_oracle(OVERLAY).is_some());
    let mut duplicate = finished.clone();
    duplicate.cards[1].oracle_id = renamed.to_owned();
    assert!(matches!(
        crate::CatalogAssembler::from_catalog(duplicate).finish(),
        Err(CatalogError::DuplicateOracleId)
    ));
    let mut noncanonical = finished;
    noncanonical.cards[1].id = id;
    assert!(matches!(
        crate::CatalogAssembler::from_catalog(noncanonical).finish(),
        Err(CatalogError::InvalidReference)
    ));
}
