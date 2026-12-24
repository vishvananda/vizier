#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, PermanentType, StaticObjectRelation};

    pub(crate) fn grants_activated_ability_while_enchanted_creature_has_subtype() {
        let source = r#"{"oracle_id":"e7819a6d-a518-4400-8e30-2a528878fd8a","name":"Lavamancer's Skill","layout":"normal","type_line":"Enchantment — Aura","mana_cost":"{1}{R}","oracle_text":"Enchant creature\nEnchanted creature has \"{T}: This creature deals 1 damage to target creature.\"\nAs long as enchanted creature is a Wizard, it has \"{T}: This creature deals 2 damage to target creature.\""}"#;
        let card = crate::compile_oracle_fixture(source, &crate::default_ruleset().unwrap())
            .expect("Lavamancer's Skill");
        let (selector, ordinal) = card
            .abilities
            .iter()
            .flat_map(|ability| &ability.spec.effects)
            .find_map(|effect| {
                if let crate::EffectSpec::StaticGrantAbility {
                    selector,
                    granted_ability_ordinal,
                } = effect
                    && !selector.subtypes.is_empty()
                {
                    Some((selector, *granted_ability_ordinal))
                } else {
                    None
                }
            })
            .expect("conditional attached grant");
        let granted = card
            .abilities
            .iter()
            .find(|a| a.ordinal == ordinal)
            .expect("granted activation");
        assert_eq!(selector.permanent_types, [PermanentType::Creature]);
        assert_eq!(selector.subtypes, ["Wizard"]);
        assert_eq!(
            selector.object_relation,
            StaticObjectRelation::AttachedToSource
        );
        assert!(matches!(&granted.ast, AbilityAst::ActivatedEffects { .. }));
    }
}
