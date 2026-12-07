use crate::{
    AbilityAst, EffectSpec, PermanentType, StaticControllerScope, StaticPermanentSelector,
};

pub(crate) fn lingering_noncreature_artifact_animation()
-> Vec<(AbilityAst, &'static str, &'static str)> {
    let selector = all_artifacts();
    vec![
        (
            crate::ability_spec::static_effect_ast(
                EffectSpec::StaticAnimateNoncreatureArtifactManaValue {
                    selector: selector.clone(),
                    continues_until_end_of_turn_after_source_leaves: true,
                },
            ),
            "static.animate_noncreature_artifact_mana_value_lingering",
            "continuous.noncreature_artifact_animation",
        ),
        (
            crate::ability_spec::static_effect_ast(EffectSpec::StaticRemoveAllAbilities {
                selector,
                continues_until_end_of_turn_after_source_leaves: true,
            }),
            "static.remove_all_abilities_lingering",
            "continuous.remove_all_abilities",
        ),
    ]
}

fn all_artifacts() -> StaticPermanentSelector {
    StaticPermanentSelector {
        permanent_types: vec![PermanentType::Artifact],
        excluded_permanent_types: Vec::new(),
        subtypes: Vec::new(),
        supertype: None,
        color: None,
        color_negated: false,
        controller: StaticControllerScope::Any,
        tapped: None,
        source_tapped: None,
        with_counter: None,
        attacking: false,
        blocking: false,
        object_relation: crate::StaticObjectRelation::Any,
    }
}

#[cfg(test)]
mod tests {
    use crate::{AbilityAst, EffectSpec, StaticOperation};

    #[test]
    fn global_artifact_animation_compiles_without_card_identity() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000180","name":"Generic Artifact Song","layout":"normal","mana_cost":"{3}{G}","type_line":"Enchantment","oracle_text":"Each noncreature artifact loses all abilities and becomes an artifact creature with power and toughness each equal to its mana value. If this enchantment leaves the battlefield, this effect continues until end of turn."}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
                .expect("global artifact animation");
        assert!(matches!(
            compiled.abilities.as_slice(),
            [
                crate::compiler::CompiledAbility {
                    ast: AbilityAst::StaticEffects { effects: animation, .. },
                    ..
                },
                crate::compiler::CompiledAbility {
                    ast: AbilityAst::StaticEffects { effects: removal, .. },
                    ..
                }
            ] if matches!(animation.as_slice(), [
                EffectSpec::StaticAnimateNoncreatureArtifactManaValue {
                    continues_until_end_of_turn_after_source_leaves: true,
                    ..
                }
            ]) && matches!(removal.as_slice(), [EffectSpec::StaticRemoveAllAbilities {
                continues_until_end_of_turn_after_source_leaves: true,
                ..
            }])
        ));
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

    #[test]
    fn nearby_artifact_animation_wording_fails_closed() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000181","name":"Near Song","layout":"normal","mana_cost":"{3}{G}","type_line":"Enchantment","oracle_text":"Each artifact loses all abilities and becomes an artifact creature with power and toughness each equal to its mana value."}"#;
        assert!(
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"),)
                .is_err()
        );
    }
}
