#[path = "contract_cloak_inspection_render.rs"]
mod cloak_inspection;
#[path = "contract_manifest_dread_render.rs"]
mod dread;

use vizier_rules::{ActionKind, Operation};

use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog};

use super::super::fragments::TokenBuilder;
use super::super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use super::{append_activation, resolution_program};

pub(in crate::rules_text) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    reminder: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if catalog.registries.mechanics.id_for("manifest-dread") == Some(ability.mechanic) {
        return dread::render(catalog, face, ability, reminder);
    }
    let program = resolution_program(catalog, ability)?;
    if let Ok(tokens) = super::super::cloak_pile_render::render(catalog, face, ability) {
        return Ok(tokens);
    }

    let instruction = crate::cloak_program::decode(program);
    if instruction
        .is_some_and(|value| value.procedure == vizier_rules::CloakProcedure::InspectedLibraryTop)
    {
        return cloak_inspection::render(program, reminder);
    }
    let action = program.operations.iter().find(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ManifestCards | ActionKind::Cloak,
                ..
            }
        )
    });
    let Some(Operation::ApplyAction {
        kind, item_bound, ..
    }) = action
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape("manifest action"));
    };
    let cloak = *kind == ActionKind::Cloak
        || catalog.registries.mechanics.id_for("cloak") == Some(ability.mechanic);
    let hand = ability.resolution_object_choice.is_some()
        || instruction.is_some_and(|value| value.procedure == vizier_rules::CloakProcedure::Hand);
    if hand && *item_bound != 1 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "manifest hand count",
        ));
    }
    let mut output = TokenBuilder::default();
    match ability.kind {
        AbilityKind::Activated => append_activation(&mut output, catalog, face, ability)?,
        AbilityKind::Triggered => output.text("When this creature dies, "),
        AbilityKind::Spell => {}
        AbilityKind::Static => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "manifest ability kind",
            ));
        }
    }
    if hand {
        output.text(if ability.kind == AbilityKind::Triggered {
            if cloak {
                "cloak a card from your hand."
            } else {
                "manifest a card from your hand."
            }
        } else {
            if cloak {
                "Cloak a card from your hand."
            } else {
                "Manifest a card from your hand."
            }
        });
    } else {
        output.text(if ability.kind == AbilityKind::Triggered {
            if cloak {
                "cloak the top "
            } else {
                "manifest the top "
            }
        } else {
            if cloak {
                "Cloak the top "
            } else {
                "Manifest the top "
            }
        });
        if *item_bound > 1 {
            output.token(RulesTextToken::Number(NumberToken {
                expression: crate::NumberExpr::Constant(i64::from(*item_bound)),
                style: NumberStyle::Word,
            }));
            output.text(" ");
        }
        output.text(if *item_bound == 1 {
            "card of your library."
        } else {
            "cards of your library."
        });
    }
    if reminder {
        let lead = if *item_bound > 1 {
            if cloak {
                " (To cloak a card, put it"
            } else {
                " (To manifest a card, put it"
            }
        } else if ability.kind == AbilityKind::Spell {
            " (Put it"
        } else {
            " (Put that card"
        };
        output.text(lead);
        output.text(if cloak { " onto the battlefield face down as a 2/2 creature with ward {2}. Turn it face up any time for its mana cost if it's a creature card.)" } else { " onto the battlefield face down as a 2/2 creature. Turn it face up any time for its mana cost if it's a creature card.)" });
    }
    Ok(output.finish())
}
