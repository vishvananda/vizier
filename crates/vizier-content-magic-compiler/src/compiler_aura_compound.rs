#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, EffectSpec, PermanentType, TargetSpecPredicate};

    pub(crate) fn enchant_artifact_or_land_compiles_as_aura_attachment_to_either_type() {
        let compiled = crate::compiler_aura::compile_enchant_fixture("Enchant artifact or land");
        let AbilityAst::SpellEffects(spell) = compiled.ast else {
            panic!("Aura spell effects");
        };
        assert_eq!(compiled.syntax_form, "keyword.enchant_artifact_or_land");
        assert_eq!(compiled.mechanic_id, "attachment.aura");
        assert_eq!(spell.targets.len(), 1);
        assert_eq!(
            spell.targets[0].predicate,
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Artifact, PermanentType::Land])
        );
        assert_eq!(spell.effects, [EffectSpec::AuraAttachment]);
    }
}
