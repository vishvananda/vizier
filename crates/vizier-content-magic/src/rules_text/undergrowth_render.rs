//! Reconstruct printed undergrowth clauses from the fully checked count dataflow.
use super::{RulesTextErrorKind, RulesTextToken};
use crate::graveyard_count_program::{self, Outcome};
use crate::{
    AbilityDefinition, AbilitySource, CounterKind, DefinitionCatalog, PermanentType,
    StaticOperation,
};

pub(super) fn entry(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    counter: CounterKind,
    card_type: PermanentType,
    number_form: bool,
) -> Vec<RulesTextToken> {
    let mut output = super::fragments::TokenBuilder::default();
    output.extend(super::fragments::object_subject(catalog, face, true));
    output.text(if number_form {
        " enters with a number of "
    } else {
        " enters with a "
    });
    output.token(RulesTextToken::Counter(counter));
    output.text(if number_form {
        "s on it equal to the number of "
    } else {
        " on it for each "
    });
    output.text(card_type.oracle_name().to_ascii_lowercase());
    output.text(if number_form {
        " cards in your graveyard."
    } else {
        " card in your graveyard."
    });
    output.finish()
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("graveyard count clause");
    let mechanic = catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .map(|entry| entry.external_id.as_str())
        .ok_or_else(invalid)?;
    let mut tokens = if mechanic == "undergrowth.life" {
        super::trigger_render::render_source_life_change_trigger(catalog, face, ability)?
    } else if let Some(id) = ability.programs.replacement {
        let StaticOperation::EntersWithGraveyardCardTypeCounters { counter, card_type } =
            crate::decode_static_operation(catalog.program(id).ok_or_else(invalid)?)
                .map_err(|_| invalid())?
        else {
            return Err(invalid());
        };
        entry(
            catalog,
            face,
            counter,
            card_type,
            mechanic.ends_with("entry_number"),
        )
    } else {
        let program = super::misc_render::resolution_program(catalog, ability)?;
        let card_type =
            graveyard_count_program::decode(program, Outcome::Damage).ok_or_else(invalid)?;
        let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
        if trigger.event != crate::TriggerEventKind::ZoneChange
            || trigger.to_zone != Some(crate::AbilityZone::Battlefield)
            || trigger.subject != crate::TriggerSubject::Source
            || trigger.from_zone.is_some()
        {
            return Err(invalid());
        }
        vec![RulesTextToken::Text(format!(
            "When this creature enters, it deals 1 damage to target opponent for each {} card in your graveyard.",
            card_type.oracle_name().to_ascii_lowercase()
        ))]
    };
    if mechanic.starts_with("undergrowth.") {
        tokens.insert(0, RulesTextToken::Text("Undergrowth — ".into()));
    }
    Ok(tokens)
}
