use crate::{PermanentType, StaticControllerScope, StaticPermanentSelector};

pub(crate) fn all_artifacts() -> StaticPermanentSelector {
    StaticPermanentSelector {
        permanent_types: vec![PermanentType::Artifact],
        type_match: crate::StaticTypeMatch::Any,
        excluded_permanent_types: Vec::new(),
        subtypes: Vec::new(),
        supertype: None,
        color: None,
        color_negated: false,
        controller: StaticControllerScope::Any,
        tapped: None,
        source_tapped: None,
        object_filter: None,
        attacking: false,
        blocking: false,
        object_relation: crate::StaticObjectRelation::Any,
        predicate: None,
    }
}

#[cfg(test)]
mod tests {
    use crate::StaticOperation;

    #[test]
    fn global_artifact_animation_compiles_without_card_identity() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000180","name":"Generic Artifact Song","layout":"normal","mana_cost":"{3}{G}","type_line":"Enchantment","oracle_text":"Each noncreature artifact loses all abilities and becomes an artifact creature with power and toughness each equal to its mana value. If this enchantment leaves the battlefield, this effect continues until end of turn."}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
                .expect("global artifact animation");
        assert_eq!(compiled.abilities.len(), 2);
        for ability in &compiled.abilities {
            assert_eq!(ability.static_selector, Some(super::all_artifacts()));
        }
        assert!(matches!(
            crate::decode_static_operation(&compiled.abilities[0].program),
            Ok(StaticOperation::AnimateNoncreatureArtifactManaValue {
                continues_until_end_of_turn_after_source_leaves: true,
            })
        ));
        assert!(matches!(
            crate::decode_static_operation(&compiled.abilities[1].program),
            Ok(StaticOperation::RemoveAllAbilities {
                continues_until_end_of_turn_after_source_leaves: true,
            })
        ));
    }
}
