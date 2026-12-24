#[cfg(test)]
pub(crate) mod tests {
    use crate::TargetSpecPredicate;

    pub(crate) fn opponent_aura_targets_an_opponent_player() {
        let compiled = crate::compiler_aura::compile_enchant_fixture("Enchant opponent");
        assert_eq!(compiled.spec.targets.len(), 1);
        assert_eq!(
            compiled.spec.targets[0].predicate,
            TargetSpecPredicate::OpponentPlayer
        );
    }
}
