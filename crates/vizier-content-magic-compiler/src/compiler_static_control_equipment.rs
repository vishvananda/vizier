#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, EffectSpec, PermanentType, StaticObjectRelation};

    pub(crate) fn control_attached_equipment_requires_the_equipment_subtype() {
        let compiled = crate::compiler_aura::compile_attached_fixture(
            "Equipment",
            "You control enchanted Equipment.",
        );
        assert_eq!(compiled.syntax_form, "static.control_attached");
        assert_eq!(compiled.mechanic_id, "continuous.control_attached");
        let AbilityAst::StaticEffects { effects, .. } = &compiled.ast else {
            panic!("static effect");
        };
        let [EffectSpec::StaticControl { selector }] = effects.as_slice() else {
            panic!("attached control");
        };
        assert_eq!(selector.permanent_types, [PermanentType::Artifact]);
        assert_eq!(selector.subtypes, ["Equipment"]);
        assert_eq!(
            selector.object_relation,
            StaticObjectRelation::AttachedToSource
        );
    }
}
