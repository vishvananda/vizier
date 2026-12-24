#[cfg(test)]
pub(crate) mod tests {
    use crate::{PermanentType, TargetSpecPredicate};

    pub(crate) fn enchant_artifact_or_land_compiles_as_aura_attachment_to_either_type() {
        let compiled = crate::compiler_aura::compile_enchant_fixture("Enchant artifact or land");
        let [target] = compiled.spec.targets.as_slice() else {
            panic!("one Aura target");
        };
        assert_eq!(
            target.predicate,
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Artifact, PermanentType::Land])
        );
        assert_eq!((target.minimum, target.maximum), (1, 1));
    }
}
