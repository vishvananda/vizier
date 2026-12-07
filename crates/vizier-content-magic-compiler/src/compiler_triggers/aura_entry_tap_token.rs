use crate::{AbilityAst, EffectSpec};

pub(crate) fn tap_and_create_token(token: EffectSpec) -> (AbilityAst, &'static str, &'static str) {
    let (mut ast, _, _) = super::source_entry_tap_attached(false);
    let AbilityAst::TriggeredEffects { effects, .. } = &mut ast else {
        unreachable!("source entry tap creates a triggered ability");
    };
    effects.push(token);
    (
        ast,
        "trigger.aura_enters_tap_and_create_token",
        "trigger.aura_enters_tap_and_create_token",
    )
}

#[cfg(test)]
#[path = "aura_entry_tap_token_tests.rs"]
pub(crate) mod tests;
