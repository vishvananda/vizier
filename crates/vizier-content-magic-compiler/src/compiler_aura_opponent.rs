#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, EffectSpec, TargetSpecPredicate};

    pub(crate) fn opponent_aura_targets_an_opponent_player() {
        let compiled = crate::compiler_aura::compile_enchant_fixture("Enchant opponent");
        let AbilityAst::SpellEffects(spec) = compiled.ast else {
            panic!("Aura spell ability");
        };
        assert_eq!(compiled.syntax_form, "keyword.enchant_opponent");
        assert_eq!(compiled.mechanic_id, "attachment.aura");
        assert_eq!(
            spec.targets[0].predicate,
            TargetSpecPredicate::OpponentPlayer
        );
        assert_eq!(spec.effects, [EffectSpec::AuraAttachment]);
    }
}
