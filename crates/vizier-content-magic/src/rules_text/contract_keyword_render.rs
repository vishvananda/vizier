//! Keyword actions decode through their shared typed contract owners.
use super::{ProgramDecoder, manifest, morph, resolution_program};
use crate::rules_text::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
use vizier_rules::ActionKind;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    mechanic: &str,
    reminder: bool,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    match mechanic {
        "morph" | "disguise" | "megamorph" => morph::render(catalog, ability).map(Some),
        "foretell" => crate::rules_text::foretell_render::render(catalog, ability).map(Some),
        "blitz" => crate::rules_text::blitz_render::render(catalog, ability, reminder).map(Some),
        "emerge" => crate::rules_text::emerge_render::render(catalog, ability, reminder).map(Some),
        "offering" => crate::rules_text::offering_render::render(ability).map(Some),
        "dash" => crate::rules_text::dash_render::render(catalog, ability, reminder).map(Some),
        "surge" => crate::rules_text::surge_render::render(catalog, ability, reminder).map(Some),
        "squad" => crate::rules_text::squad_render::render(catalog, ability).map(Some),
        "offspring" => crate::rules_text::offspring_render::render(catalog, ability).map(Some),
        "trigger.survival" | "trigger.second_main_tapped" => {
            crate::rules_text::survival_render::render(catalog, face, ability, reminder).map(Some)
        }
        "web-slinging" => {
            crate::rules_text::web_slinging_render::render(catalog, ability, reminder).map(Some)
        }
        "warp" => crate::rules_text::warp_render::render(catalog, ability).map(Some),
        "casting.evoke" => {
            crate::rules_text::evoke_render::render(catalog, face, ability).map(Some)
        }
        "casting.rebound" => {
            let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
            decoder.require_action(ActionKind::ReboundChoice)?;
            Ok(Some(vec![RulesTextToken::Text("Rebound".to_owned())]))
        }
        "casting.miracle" => {
            let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
            decoder.require_action(ActionKind::MiracleChoice)?;
            crate::rules_text::miracle_render::render(catalog, face).map(Some)
        }
        "casting.madness" => {
            let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
            decoder.require_action(ActionKind::MadnessChoice)?;
            crate::rules_text::madness_render::render(catalog, face).map(Some)
        }
        "cloak" | "cloak.turn_face_up" | "manifest" | "manifest-dread" => {
            manifest::render(catalog, face, ability, reminder).map(Some)
        }
        "hideaway" | "hideaway.return_to_hand" => {
            super::hideaway::render(catalog, face, ability, reminder).map(Some)
        }
        _ => Ok(None),
    }
}
