//! CR 702.163: an untargeted entry trigger creates and equips one fixed Rebel.
use crate::{AbilityAst, AbilityZone, EffectPrimitive, EffectSpec};

pub(crate) fn for_mirrodin() -> (AbilityAst, &'static str, &'static str) {
    let token = crate::compiler_token::creature_token(
        "Rebel Token",
        vec![crate::ManaColor::Red],
        &["Rebel"],
        2,
        2,
    );
    (
        crate::compiler_triggers::source_zone_change_effect_ast(
            None,
            Some(AbilityZone::Battlefield),
            EffectSpec::Primitive(EffectPrimitive::TokenCreationWithSourceAttachment { token }),
        ),
        "keyword.for_mirrodin",
        "keyword.for_mirrodin",
    )
}

#[cfg(test)]
#[path = "compiler_for_mirrodin_tests.rs"]
pub(crate) mod tests;
