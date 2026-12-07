//! Render Learn from its canonical typed program, never from saved Oracle text.
use super::fragments::{TokenBuilder, ability_activation_prefix, object_subject};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog,
    TriggerEventKind, TriggerSubject,
};
pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = RulesTextErrorKind::InvalidProgramShape("learn");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(|| invalid.clone())?;
    let prefix = crate::decode_learn_prefix(program).ok_or_else(|| invalid.clone())?;
    let mut out = TokenBuilder::default();
    if let Some(prefix) = prefix {
        if ability.kind != AbilityKind::Spell {
            return Err(invalid);
        }
        match prefix {
            crate::LearnPrefix::Draw(1) => out.text("Draw a card.\n"),
            crate::LearnPrefix::Draw(value) => out.text(format!("Draw {value} cards.\n")),
            crate::LearnPrefix::GainLife(value) => out.text(format!("You gain {value} life.\n")),
        }
    }
    match ability.kind {
        AbilityKind::Spell => out.text("Learn."),
        AbilityKind::Activated => {
            out.extend(ability_activation_prefix(catalog, face, ability)?);
            out.text("Learn.");
        }
        AbilityKind::Triggered => {
            let trigger = ability.trigger.as_ref().ok_or_else(|| invalid.clone())?;
            if trigger.event != TriggerEventKind::ZoneChange
                || trigger.subject != TriggerSubject::Source
            {
                return Err(invalid);
            }
            out.text("When ");
            out.extend(object_subject(catalog, face, false));
            if trigger.to_zone == Some(AbilityZone::Battlefield) {
                out.text(" enters, learn.");
            } else if trigger.from_zone == Some(AbilityZone::Battlefield)
                && trigger.to_zone == Some(AbilityZone::Graveyard)
            {
                out.text(" dies, learn.");
            } else {
                return Err(invalid);
            }
        }
        AbilityKind::Static => return Err(invalid),
    }
    Ok(out.finish())
}
