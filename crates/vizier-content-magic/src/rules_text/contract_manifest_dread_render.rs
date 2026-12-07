use super::super::{ProgramDecoder, append_activation, resolution_program};
use crate::rules_text::fragments::{TokenBuilder, source_subject};
use crate::rules_text::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, TriggerEventKind};
use vizier_rules::ActionKind;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    reminder: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    ProgramDecoder::new(resolution_program(catalog, ability)?)?
        .require_action(ActionKind::ManifestFromInspectedLibraryTop)?;
    let mut output = TokenBuilder::default();
    match ability.kind {
        AbilityKind::Activated => append_activation(&mut output, catalog, face, ability)?,
        AbilityKind::Triggered => {
            let trigger =
                ability
                    .trigger
                    .as_ref()
                    .ok_or(RulesTextErrorKind::InvalidProgramShape(
                        "manifest dread trigger",
                    ))?;
            if trigger.event != TriggerEventKind::ZoneChange {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "manifest dread event",
                ));
            }
            if trigger.to_zone == Some(crate::AbilityZone::Battlefield) {
                output.text("When ");
                output.extend(source_subject(catalog, face, ability, false));
                output.text(" enters, ");
            } else if trigger.from_zone == Some(crate::AbilityZone::Battlefield)
                && trigger.to_zone == Some(crate::AbilityZone::Graveyard)
            {
                output.text("When ");
                output.extend(source_subject(catalog, face, ability, false));
                output.text(" dies, ");
            } else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "manifest dread zones",
                ));
            }
        }
        AbilityKind::Spell => {}
        AbilityKind::Static => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "manifest dread ability",
            ));
        }
    }
    output.text(if ability.kind == AbilityKind::Triggered {
        "manifest dread."
    } else {
        "Manifest dread."
    });
    if reminder {
        output.text(" (Look at the top two cards of your library. Put one onto the battlefield face down as a 2/2 creature and the other into your graveyard. Turn it face up any time for its mana cost if it's a creature card.)");
    }
    Ok(output.finish())
}
