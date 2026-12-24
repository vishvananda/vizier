#[cfg(test)]
pub(crate) mod tests {
    use crate::{PermanentType, TargetSpecPredicate, TargetSpecPredicateInput};
    use vizier_rules::ObjectPredicate;

    pub(crate) fn enchant_creature_or_planeswalker_you_control_has_a_typed_controller_target() {
        let compiled = crate::compiler_aura::compile_enchant_fixture(
            "Enchant creature or planeswalker you control",
        );
        let [target] = compiled.spec.targets.as_slice() else {
            panic!("one Aura target");
        };
        let TargetSpecPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Permanent,
            predicate: ObjectPredicate::All(parts),
            inputs,
        } = &target.predicate
        else {
            panic!("expected a controlled creature or planeswalker target");
        };
        assert_eq!(inputs, &[TargetSpecPredicateInput::Controller]);
        assert_eq!(parts.len(), 2);
        assert!(parts.contains(&ObjectPredicate::CardTypes(
            PermanentType::Creature.runtime_bit() | PermanentType::Planeswalker.runtime_bit()
        )));
        assert!(parts.contains(&ObjectPredicate::ControlledBy(0)));
        assert_eq!((target.minimum, target.maximum), (1, 1));
    }
}
