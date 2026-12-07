use super::{AbilityAst, PermanentSelector};

pub(super) fn targeted_destroy_ast(
    predicate: crate::TargetSpecPredicate,
    regeneration_allowed: bool,
) -> AbilityAst {
    crate::ability_spec::spell_effects(
        vec![crate::ability_spec::one(predicate)],
        vec![crate::EffectSpec::DestroyObject {
            recipient: crate::EffectRecipient::Target,
            regeneration_allowed,
        }],
        None,
    )
}

pub(super) fn destroy_all_ast(
    selector: PermanentSelector,
    regeneration_allowed: bool,
) -> AbilityAst {
    crate::ability_spec::spell_effects(
        Vec::new(),
        vec![crate::EffectSpec::DestroyAll {
            selector,
            regeneration_allowed,
        }],
        None,
    )
}
