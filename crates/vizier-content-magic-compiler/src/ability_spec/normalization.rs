//! Magic policy leaves for the shared ability-normalization pass.
use super::{AbilityZone, ActivationSpec, EffectDuration, EffectSpec, SpellEffectSpec};
use crate::MagicAbilityVocabulary;
use vizier_content_text::{GrantedAbility, NormalizationVocabulary, SpellParts, StaticParts};

impl NormalizationVocabulary for MagicAbilityVocabulary {
    fn activation_zones(activation: &ActivationSpec) -> Vec<AbilityZone> {
        activation
            .active_zones
            .clone()
            .unwrap_or_else(|| vec![AbilityZone::Battlefield])
    }
    fn spell_parts(spell: &SpellEffectSpec) -> SpellParts<Self> {
        SpellParts {
            active_zones: vec![if spell.effects.iter().any(|effect| {
                matches!(
                    effect,
                    EffectSpec::Primitive(crate::EffectPrimitive::DefineCharacteristics { .. })
                )
            }) {
                AbilityZone::Any
            } else {
                AbilityZone::Stack
            }],
            additional_costs: spell.additional_costs.clone(),
            targets: spell.targets.clone(),
            mode_choice: spell.mode_choice.clone(),
            effects: spell.effects.clone(),
            duration: spell.duration.clone(),
        }
    }
    fn grant_parts(grant: &GrantedAbility<'_, Self>) -> StaticParts<Self> {
        // A self-grant must function in the zones of its granted ability.
        // Grants to other objects retain the ordinary battlefield scope.
        let active_zones = if grant.selector.object_relation == crate::StaticObjectRelation::Source
        {
            super::AbilitySpec::from_ast(grant.granted).active_zones
        } else {
            vec![AbilityZone::Battlefield]
        };
        StaticParts {
            active_zones,
            effects: vec![crate::compiler_permanent_condition::wrap_static_effect(
                EffectSpec::StaticGrantAbility {
                    selector: grant.selector.clone(),
                    granted_ability_ordinal: grant.ordinal,
                },
                grant.condition.clone(),
            )],
            duration: Some(EffectDuration::WhileSource),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AbilityAst, AbilityKind, AbilitySpec, CharacteristicExpression};

    #[test]
    fn game_zone_defaults_preserve_explicit_scopes_and_characteristic_definitions() {
        let definition = EffectSpec::Primitive(crate::EffectPrimitive::DefineCharacteristics {
            definitions: crate::CharacteristicValues {
                values: [Some(CharacteristicExpression::Constant(3)), None],
                keys: std::marker::PhantomData,
            },
        });
        let spell = crate::ability_spec::spell_effects(Vec::new(), vec![definition.clone()], None);
        let spec = AbilitySpec::from_ast(&spell);
        assert_eq!(spec.kind, AbilityKind::Spell);
        assert_eq!(spec.active_zones, vec![AbilityZone::Any]);
        let static_rule = AbilityAst::StaticEffects {
            active_zones: vec![AbilityZone::Hand],
            effects: vec![definition],
            duration: None,
        };
        assert_eq!(
            AbilitySpec::from_ast(&static_rule).active_zones,
            vec![AbilityZone::Hand]
        );
        let mut activation = crate::ability_spec::activation(None, false, false, false, Vec::new());
        for (zones, expected) in [
            (None, vec![AbilityZone::Battlefield]),
            (Some(Vec::new()), Vec::new()),
            (
                Some(vec![AbilityZone::Graveyard, AbilityZone::Exile]),
                vec![AbilityZone::Graveyard, AbilityZone::Exile],
            ),
        ] {
            activation.active_zones = zones;
            let ast = crate::ability_spec::activated_effects(
                activation.clone(),
                Vec::new(),
                Vec::new(),
                None,
            );
            assert_eq!(AbilitySpec::from_ast(&ast).active_zones, expected);
        }
    }
}
