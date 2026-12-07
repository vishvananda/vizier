//! Render the composed Support 2 and temporary control spell contract.

use crate::{
    AbilityDefinition, AbilityKind, DefinitionCatalog, GrantedKeyword, StaticOperation,
    TargetGroupDefinition, TargetPredicate, decode_static_operation,
};
use vizier_rules::ProgramKind;

use super::super::fragments::{TokenBuilder, target_phrase};
use super::super::misc_render::resolution_program;
use super::super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("Support 2 and temporary control");
    let [support_target, control_target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Spell
        || !creature_target_group(support_target, creature, 0, 2)
        || !creature_target_group(control_target, creature, 1, 1)
    {
        return Err(invalid());
    }

    let program = resolution_program(catalog, ability)?;
    if program.kind != ProgramKind::Resolution
        || program != &crate::support_temporary_control_program::program()
    {
        return Err(invalid());
    }
    let [control, haste] = ability.programs.continuous.as_slice() else {
        return Err(invalid());
    };
    if decode_static_operation(catalog.program(*control).ok_or_else(invalid)?)
        != Ok(StaticOperation::SetCapturedController {
            target_capture: 0,
            controller_capture: 1,
        })
        || decode_static_operation(catalog.program(*haste).ok_or_else(invalid)?)
            != Ok(StaticOperation::GrantKeyword {
                target_capture: 0,
                keyword: GrantedKeyword::Haste,
            })
    {
        return Err(invalid());
    }

    let mut output = TokenBuilder::default();
    output.text("Support 2.\nGain control of target ");
    output.extend(target_phrase(catalog, control_target)?);
    output.text(" until end of turn. Untap that creature. It gains haste until end of turn.");
    Ok(output.finish())
}

fn creature_target_group(
    target: &TargetGroupDefinition,
    creature: crate::CardTypeId,
    minimum: u16,
    maximum: u16,
) -> bool {
    target.minimum == minimum
        && target.maximum == maximum
        && target.distinct
        && target.chooser == crate::TargetChooser::AbilityController
        && target.predicate == TargetPredicate::PermanentTypes(vec![creature])
}
