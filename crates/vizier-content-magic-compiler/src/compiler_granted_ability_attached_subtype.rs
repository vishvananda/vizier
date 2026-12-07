#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, PermanentType, StaticObjectRelation};

    pub(crate) fn grants_activated_ability_while_enchanted_creature_has_subtype() {
        let source = r#"{"oracle_id":"e7819a6d-a518-4400-8e30-2a528878fd8a","name":"Lavamancer's Skill","layout":"normal","type_line":"Enchantment — Aura","mana_cost":"{1}{R}","oracle_text":"Enchant creature\nEnchanted creature has \"{T}: This creature deals 1 damage to target creature.\"\nAs long as enchanted creature is a Wizard, it has \"{T}: This creature deals 2 damage to target creature.\""}"#;
        let card = crate::compile_oracle_fixture(source, &crate::default_ruleset().unwrap())
            .expect("Lavamancer's Skill");
        let ast = &card.abilities.iter().find(|ability| {
            matches!(&ability.ast, AbilityAst::StaticGrantAbility { selector, .. } if !selector.subtypes.is_empty())
        }).expect("conditional attached grant").ast;
        let AbilityAst::StaticGrantAbility {
            selector, granted, ..
        } = ast
        else {
            panic!("static grant ability");
        };
        assert_eq!(selector.permanent_types, [PermanentType::Creature]);
        assert_eq!(selector.subtypes, ["Wizard"]);
        assert_eq!(
            selector.object_relation,
            StaticObjectRelation::AttachedToSource
        );
        assert!(matches!(
            granted.as_ref(),
            AbilityAst::ActivatedEffects { .. }
        ));
    }
}
