use crate::{
    CardCompilerInput, CatalogCompilationError, CatalogRulesTextPolicy, CompiledCard,
    UnsupportedReason, compile_catalog, default_ruleset,
};
fn source(kind: &str, text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-0000000000d1",
        "name": "Binding Probe", "layout": "normal", "type_line": kind,
        "oracle_text": text,
    }))
    .unwrap()
}
fn compile(kind: &str, text: &str) -> CompiledCard {
    CardCompilerInput::Oracle(source(kind, text))
        .compile(&default_ruleset().unwrap())
        .unwrap()
}
fn catalog(card: CompiledCard) -> crate::CompiledCatalog {
    compile_catalog(
        &default_ruleset().unwrap(),
        vec![card],
        None,
        CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap()
}
#[test]
fn composite_abilities_with_the_same_source_ordinal_bind_distinct_definitions() {
    let card = compile(
        "Creature",
        "When this creature enters or dies, create a Food token.",
    );
    card.validate_sources().unwrap();
    let result = catalog(card.clone());
    let face_id = result.catalog.cards[0].default_face;
    let face = result.catalog.face(face_id).unwrap();
    let [first, second] = face.abilities.as_slice() else {
        panic!("one definition for each source trigger");
    };
    assert_ne!(first, second);
    assert_eq!(card.abilities[0].ordinal, card.abilities[1].ordinal);
    for (&id, source) in face.abilities.iter().zip(&card.abilities) {
        let ability = result.catalog.ability(id).unwrap();
        assert_eq!(ability.owner, crate::AbilityOwner::Face(face_id));
        assert_eq!(ability.ordinal, source.ordinal);
        assert_eq!(
            result.catalog.program(ability.programs.resolution.unwrap()),
            Some(&source.program)
        );
    }
    assert!(
        card.tokens
            .iter()
            .flat_map(|token| &token.abilities)
            .all(|ability| ability.syntax_origin.is_none())
    );
    assert!(
        result.catalog.abilities.len() > face.abilities.len(),
        "generated token ability is admitted without a printed origin"
    );
}
#[test]
fn nonintrinsic_station_rules_keep_their_source_binding() {
    let card = compile("Artifact — Spacecraft", "Station\n2+ | {0}: Draw a card.");
    card.validate_sources().unwrap();
    let granted = card
        .abilities
        .iter()
        .find(|ability| !ability.intrinsic)
        .unwrap();
    assert_eq!(granted.source, "{0}: Draw a card.");
    let result = catalog(card.clone());
    let face_id = result.catalog.cards[0].default_face;
    let face = result.catalog.face(face_id).unwrap();
    assert_eq!(
        face.abilities.len(),
        card.abilities
            .iter()
            .filter(|ability| ability.intrinsic)
            .count()
    );
    let definition = result
        .catalog
        .abilities
        .iter()
        .find(|ability| {
            ability.owner == crate::AbilityOwner::Face(face_id)
                && ability.ordinal == granted.ordinal
                && ability
                    .programs
                    .resolution
                    .and_then(|id| result.catalog.program(id))
                    == Some(&granted.program)
        })
        .unwrap();
    assert!(!face.abilities.contains(&definition.id));
}
#[test]
fn binding_refuses_changed_bodies_costs_definitions_and_missing_dependencies() {
    let input = compile("Artifact", "{2}: Draw a card.");
    for text in ["{2}: Draw two cards.", "{3}: Draw a card."] {
        let mut changed = input.clone();
        changed.abilities = compile("Artifact", text).abilities;
        assert!(matches!(
            compile_catalog(
                &default_ruleset().unwrap(),
                vec![changed],
                None,
                CatalogRulesTextPolicy::RequireComplete,
            ),
            Err(CatalogCompilationError::Compilation(coverage))
                if coverage.diagnostics.iter().any(|diagnostic| diagnostic.reason == UnsupportedReason::InvalidSource)
        ));
    }
    let mut missing = input.clone();
    missing.abilities.clear();
    assert!(missing.validate_sources().is_err());
    let mut changed = input.clone();
    changed.abilities[0]
        .spec
        .activation
        .as_mut()
        .unwrap()
        .taps_source = true;
    assert!(changed.validate_sources().is_err());
    let result = catalog(input);
    for field in 0..3 {
        let mut changed = result.catalog.clone();
        match field {
            0 => changed.abilities.clear(),
            1 => changed.programs.clear(),
            2 => changed.costs.clear(),
            _ => unreachable!(),
        }
        assert!(vizier_content_magic::AdmittedCatalog::new(&changed, &result.ruleset).is_err());
    }
}
#[test]
fn bound_conditions_and_modes_include_their_actual_programs() {
    let conditional = compile(
        "Creature — Spirit",
        "At the beginning of your upkeep, if this card is in your graveyard with three or more creature cards above it, you may put this card onto the battlefield.",
    );
    let condition = conditional.abilities[0].condition_program.clone().unwrap();
    let result = catalog(conditional);
    assert_eq!(
        result
            .catalog
            .program(result.catalog.abilities[0].programs.condition.unwrap()),
        Some(&condition)
    );
    let modal = compile(
        "Instant",
        "Choose one —\n• Target player gains 3 life.\n• Prevent the next 3 damage that would be dealt to any target this turn.",
    );
    let programs = modal.abilities[0]
        .modes
        .iter()
        .map(|mode| mode.program.clone())
        .collect::<Vec<_>>();
    assert_eq!(programs.len(), 2);
    let result = catalog(modal);
    let modes = &result.catalog.abilities[0]
        .mode_choice
        .as_ref()
        .unwrap()
        .modes;
    assert_eq!(modes.len(), programs.len());
    for (mode, program) in modes.iter().zip(&programs) {
        assert_eq!(result.catalog.program(mode.program), Some(program));
    }
}
#[test]
fn structured_abilities_do_not_gain_parser_bindings() {
    let input = source("Sorcery", "");
    let card = crate::compile_structured_card(
        input,
        &[crate::StructuredAbility {
            face_index: 0,
            ordinal: 0,
            ast: crate::compiler_draw::controller_draw_spell(1).0,
        }],
        &default_ruleset().unwrap(),
    )
    .unwrap();
    assert!(matches!(
        compile_catalog(
            &default_ruleset().unwrap(),
            vec![card.clone()],
            None,
            CatalogRulesTextPolicy::RequireComplete
        ),
        Err(crate::CatalogCompilationError::RulesText(_))
    ));
    let result = compile_catalog(
        &default_ruleset().unwrap(),
        vec![card],
        None,
        CatalogRulesTextPolicy::AllowSyntheticOverlay,
    )
    .unwrap();
    assert_eq!(result.catalog.abilities.len(), 1);
    assert!(result.ability_syntax.records.is_empty());
}
