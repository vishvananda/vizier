//! Source-entry modes reuse the lowered spell and zone-change trigger.
use crate::AbilityAst;

pub(crate) fn from_spell(
    card_name: &str,
    subject: &str,
    spell: crate::SpellEffectSpec,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let syntax = if matches!(
        subject,
        "this creature"
            | "this artifact"
            | "this enchantment"
            | "this land"
            | "this planeswalker"
            | "this permanent"
            | "this Aura"
            | "this card"
            | "this token"
    ) {
        "trigger.source_entry_modal"
    } else if !card_name.is_empty() && subject == card_name {
        "trigger.source_entry_modal_named"
    } else if card_name
        .split_once(", ")
        .is_some_and(|(short, _)| subject == short)
    {
        "trigger.source_entry_modal_short_named"
    } else {
        return None;
    };
    let mut ast = super::source_entry_trigger_ast(None, None, Vec::new());
    let AbilityAst::TriggeredEffects { mode_choice, .. } = &mut ast else {
        return None;
    };
    *mode_choice = spell.mode_choice;
    mode_choice.as_ref()?;
    Some((ast, syntax, "trigger.source_entry_modal"))
}
