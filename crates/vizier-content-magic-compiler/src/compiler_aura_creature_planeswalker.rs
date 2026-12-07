#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, EffectSpec, PermanentType, TargetSpecPredicate, ability_spec::one};

    pub(crate) fn enchant_creature_or_planeswalker_you_control_has_a_typed_controller_target() {
        let compiled = crate::compiler_aura::compile_enchant_fixture(
            "Enchant creature or planeswalker you control",
        );
        assert_eq!(
            compiled.syntax_form,
            "keyword.enchant_creature_or_planeswalker_you_control"
        );
        assert_eq!(compiled.mechanic_id, "attachment.aura");
        let AbilityAst::SpellEffects(spell) = compiled.ast else {
            panic!("expected Aura spell effects");
        };
        assert_eq!(
            spell.targets,
            [one(TargetSpecPredicate::SourceControllerPermanentTypes(
                vec![PermanentType::Creature, PermanentType::Planeswalker,]
            ))]
        );
        assert_eq!(spell.effects, [EffectSpec::AuraAttachment]);
    }
}
