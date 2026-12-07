//! Step-triggered modes compose the existing step lead and modal instruction grammar.
use crate::{AbilityAst, SourceTapCondition};

pub(crate) fn from_spell(
    step: crate::TriggerStep,
    scope: crate::TriggerControllerScope,
    spell: crate::SpellEffectSpec,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let trigger = crate::ability_spec::step_trigger_spec(step, scope, SourceTapCondition::Any);
    let mut ast = crate::ability_spec::trigger_ast(trigger, Vec::new());
    if let AbilityAst::TriggeredEffects { mode_choice, .. } = &mut ast {
        *mode_choice = spell.mode_choice;
        mode_choice.as_ref()?;
    }
    Some((ast, "trigger.step_modal", "trigger.step_modal"))
}
