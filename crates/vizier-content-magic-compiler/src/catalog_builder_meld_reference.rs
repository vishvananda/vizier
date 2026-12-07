//! Preserve the printed subject in meld and companion abilities.
use crate::compiler_clause_parts::ClauseCursor;
use crate::{AbilityTrait, CompiledAbility};

pub(super) fn printed_trait(ability: &CompiledAbility, source_name: &str) -> Option<AbilityTrait> {
    let reference = match ability.syntax_form.as_str() {
        "activated.meld" | "trigger.meld" | "trigger.attacking_meld" => {
            let (_, condition) = ability
                .source
                .split_once("If ")
                .or_else(|| ability.source.split_once("if "))?;
            let mut cursor = ClauseCursor::new(condition);
            if ability.syntax_form != "trigger.attacking_meld" {
                cursor.take("you both own and control ").then_some(())?;
            }
            cursor.take_until(" and a creature named ")?
        }
        "trigger.source_attacks_create_attacking_tokens" => {
            let mut cursor = ClauseCursor::new(&ability.source);
            cursor.take("Whenever ").then_some(())?;
            cursor.take_until(" attacks, create ")?
        }
        "trigger.source_graveyard_discard_draw" => {
            let mut cursor = ClauseCursor::new(&ability.source);
            cursor.take("When ").then_some(())?;
            cursor.take_until(" enters from your graveyard, ")?
        }
        "trigger.source_enters_optional_bounded_return"
        | "trigger.source_entry_other_creatures_buff" => {
            let mut cursor = ClauseCursor::new(&ability.source);
            cursor.take("When ").then_some(())?;
            cursor.take_until(" enters, ")?
        }
        _ => return None,
    };
    if reference == source_name {
        return Some(AbilityTrait::CardNameSelfReference);
    }
    let mut name = ClauseCursor::new(source_name);
    (name.take(reference) && (name.take(", ") || name.take(" the ")))
        .then_some(AbilityTrait::ShortCardNameSelfReference)
}
