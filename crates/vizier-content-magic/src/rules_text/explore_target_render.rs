//! Source-blind rendering of the existing explore action on an owned target.
use super::{
    RulesTextErrorKind, RulesTextToken,
    fragments::{TokenBuilder, ability_activation_prefix, activation_suffix},
};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
use vizier_rules::{ActionKind, Operation, Register, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("targeted explore");
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    if program.parameters != [target, controller]
        || program.operations
            != [
                Operation::ValidateTarget {
                    target,
                    target_spec: 1,
                },
                Operation::ApplyAction {
                    kind: ActionKind::Explore,
                    inputs: vec![target, controller],
                    continuation_slot: Some(0),
                    item_bound: 1,
                },
                Operation::Return,
            ]
    {
        return Err(invalid());
    }
    let [group] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    if group.predicate != crate::TargetPredicate::SourceControllerPermanentTypes(vec![creature])
        || group.minimum != 1
        || group.maximum != 1
    {
        return Err(invalid());
    }
    let activation = ability.activation.as_ref().ok_or_else(invalid)?;
    if activation.is_mana_ability {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Target creature you control explores.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}
