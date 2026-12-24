//! Fixed Snow grants use the typed supertype contribution.
use super::*;
use oracle_ir_grammar::model::mtg_types::SuperType;

/// The one contribution of a supertype change.
fn supertype_change(change: &ir::Change) -> super::Change {
    let mut lowered =
        super::characteristic::lower(&mut Lowering::default(), &mut Scope::default(), change)
            .expect("a type-layer change")
            .unwrap();
    assert_eq!(lowered.len(), 1);
    lowered.remove(0)
}

#[test]
fn snow_grant_is_a_constant_typed_contribution() {
    let change = ir::Change::AddSupertype(SuperType::Snow);
    let lowered = supertype_change(&change);
    assert_eq!(
        lowered.kind,
        super::Emission::Contribution(ContributionKind::GrantSupertype)
    );
    assert!(lowered.values.is_empty());
    assert_eq!(
        lowered.constants,
        Some(vec![vizier_content_magic::Supertype::Snow.runtime_tag()])
    );
}

#[test]
fn any_supertype_is_added_or_removed_and_no_other_change_is_read_here() {
    // A change of one supertype keeps the others (rule 205.4b).
    for (change, kind) in [
        (
            ir::Change::AddSupertype(SuperType::Basic),
            ContributionKind::GrantSupertype,
        ),
        (
            ir::Change::RemoveSupertype(SuperType::Legendary),
            ContributionKind::RemoveSupertype,
        ),
    ] {
        assert_eq!(
            supertype_change(&change).kind,
            super::Emission::Contribution(kind)
        );
    }
    assert!(
        super::characteristic::lower(
            &mut Lowering::default(),
            &mut Scope::default(),
            &ir::Change::ChosenAbility,
        )
        .is_none()
    );
}

#[test]
fn legendary_grant_uses_the_existing_captured_supertype() {
    let change = ir::Change::AddSupertype(SuperType::Legendary);
    let lowered = supertype_change(&change);
    let group = super::multiple::build(&[lowered]);
    assert!(matches!(
        vizier_content_magic::decode_static_operation(&group.programs[0]),
        Ok(vizier_content_magic::StaticOperation::GrantSupertype {
            supertype: vizier_content_magic::Supertype::Legendary,
            ..
        })
    ));
}

#[test]
fn snow_removal_uses_a_captured_typed_value_for_a_generic_target() {
    use crate::oracle_node::CompilePath;
    let source = serde_json::from_str(r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb54","name":"Snow Removal Witness","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target permanent isn't snow until end of turn."}"#).unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = grammar.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    assert!(matches!(
        vizier_content_magic::decode_static_operation(&card.abilities[0].continuous_programs[0]),
        Ok(vizier_content_magic::StaticOperation::RemoveCapturedSupertype { .. })
    ));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn standalone_snow_spell_links_its_typed_supertype_in_both_registries() {
    use crate::oracle_node::CompilePath;
    let source = serde_json::from_str(r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb51","name":"Snow Grant Witness","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target permanent becomes snow until end of turn."}"#).unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = grammar.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    assert!(card.abilities[0].spec.effects.is_empty());
    assert!(matches!(
        vizier_content_magic::decode_static_operation(&card.abilities[0].continuous_programs[0]),
        Ok(vizier_content_magic::StaticOperation::GrantSupertype {
            supertype: vizier_content_magic::Supertype::Snow,
            ..
        })
    ));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    assert!(
        linked
            .semantic(vizier_rules::SemanticNamespace::Supertype, "Snow")
            .is_some()
    );
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    assert!(catalog.registries.supertypes.id_for("Snow").is_some());
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn modal_snow_grant_binds_its_own_target_and_registers_snow() {
    use crate::oracle_node::CompilePath;
    let source = serde_json::from_str(r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb53","name":"Modal Snow Witness","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Choose one —\n• Target permanent becomes snow until end of turn.\n• Draw a card."}"#).unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = grammar.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let ability = &card.abilities[0];
    assert_eq!(ability.modes.len(), 2);
    assert!(
        ability.modes[0]
            .continuous_programs
            .iter()
            .any(|program| matches!(
                vizier_content_magic::decode_static_operation(program),
                Ok(vizier_content_magic::StaticOperation::GrantSupertype {
                    supertype: vizier_content_magic::Supertype::Snow,
                    ..
                })
            ))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let choice = catalog.abilities[0].mode_choice.as_ref().unwrap();
    assert_eq!(choice.modes[0].targets.len(), 1);
    assert!(choice.modes[1].targets.is_empty());
    assert!(catalog.registries.supertypes.id_for("Snow").is_some());
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
