use vizier_rules::{ActionKind, Operation};

use crate::{AbilityDefinition, AbilityKind, DefinitionCatalog};

use super::super::fragments::{TokenBuilder, mana_cost_tokens};
use super::super::token::{RulesTextErrorKind, RulesTextToken};
use super::resolution_program;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let disguise = catalog.registries.mechanics.id_for("disguise") == Some(ability.mechanic);
    let megamorph = catalog.registries.mechanics.id_for("megamorph") == Some(ability.mechanic);
    let operations = &resolution_program(catalog, ability)?.operations;
    if ability.kind != AbilityKind::Activated
        || if disguise || megamorph {
            !is_turn_face_up(
                operations,
                if megamorph {
                    ActionKind::TurnSourceFaceUpWithPlusOneCounter
                } else {
                    ActionKind::TurnSourceFaceUp
                },
            )
        } else {
            !matches!(operations.as_slice(), [Operation::Return])
        }
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "morph special action",
        ));
    }
    let cost = ability
        .activation
        .as_ref()
        .and_then(|activation| activation.mana_cost)
        .ok_or(RulesTextErrorKind::InvalidProgramShape("morph cost"))?;
    let mut output = TokenBuilder::default();
    output.text(if disguise {
        "Disguise "
    } else if megamorph {
        "Megamorph "
    } else {
        "Morph "
    });
    output.extend(mana_cost_tokens(catalog, cost)?);
    Ok(output.finish())
}

fn is_turn_face_up(operations: &[Operation], expected: ActionKind) -> bool {
    matches!(operations,
        [Operation::ValidateTarget { target, target_spec },
         Operation::ApplyAction { kind, inputs, continuation_slot: None, item_bound: 1 },
         Operation::Return]
        if *kind == expected && *target_spec == vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC && inputs.as_slice() == [*target])
}
