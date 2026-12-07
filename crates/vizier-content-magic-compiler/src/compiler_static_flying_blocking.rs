use vizier_rules::{Program, RestrictionKind};

pub(crate) fn require_all_flying() -> (crate::AbilityAst, &'static str, &'static str) {
    // Keep the intrinsic requirement's unfiltered source selector.
    let mut selector = crate::compiler_static::attached_creature_selector(Vec::new());
    selector.permanent_types.clear();
    selector.object_relation = crate::StaticObjectRelation::Source;
    (
        crate::ability_spec::static_effect_ast(
            crate::EffectSpec::StaticAttachedMustBeBlockedByAllAble {
                selector,
                flying_only: true,
            },
        ),
        "static.must_be_blocked_by_all_flying",
        "combat.flying_blocking_requirement",
    )
}

pub(crate) fn program() -> Program {
    crate::compiler_effects::constant_restriction_program(
        Vec::new(),
        RestrictionKind::MustBeBlockedByAllFlying,
    )
}
