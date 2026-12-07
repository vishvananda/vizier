//! The controller-upkeep "destroy the creature with the least power" trigger.
use super::super::fragments::TokenBuilder;
use super::super::token::{RulesTextErrorKind, RulesTextToken, TermCase};
use super::{SimpleTriggerContext, append_simple_trigger_prefix};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, GrantedKeyword, PermanentType};
use vizier_rules::{
    ActionKind, MAXIMUM_BOUNDED_ITEMS, Operation, RegionKind, SelectorKind, ValueType,
};

pub(in super::super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "extremal destruction trigger",
        ))?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "extremal destruction program",
        ))?;
    let [player] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "extremal destruction player parameter",
        ));
    };
    let [
        Operation::ResolveRegion {
            out: battlefield,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::ConstInt {
            out: permanent_types,
            value: permanent_type_mask,
        },
        Operation::Select {
            out: candidates,
            selector: SelectorKind::ObjectsInRegionByCardType,
            inputs: region_inputs,
            maximum: region_maximum,
        },
        Operation::Select {
            out: selected,
            selector: SelectorKind::ObjectsInSetWithLeastPower,
            inputs: extremum_inputs,
            maximum: extremum_maximum,
        },
        Operation::ConstInt {
            out: indestructible,
            value: keyword,
        },
        Operation::Select {
            out: destroyable,
            selector: SelectorKind::ObjectsInSetWithoutKeyword,
            inputs: filter_inputs,
            maximum: filter_maximum,
        },
        Operation::ConstBool {
            out: regeneration,
            value: false,
        },
        Operation::ConstBool {
            out: optional,
            value: false,
        },
        Operation::ApplyAction {
            kind: ActionKind::ChooseAndDestroyOneObject,
            inputs: action_inputs,
            continuation_slot: Some(0),
            item_bound,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "typed extremal destruction operations",
        ));
    };
    if player.value_type != ValueType::Player
        || *permanent_type_mask != i64::from(PermanentType::Creature.runtime_bit())
        || region_inputs.as_slice() != [*battlefield, *permanent_types]
        || extremum_inputs.as_slice() != [*candidates]
        || *keyword != GrantedKeyword::Indestructible.runtime_tag()
        || filter_inputs.as_slice() != [*selected, *indestructible]
        || action_inputs.as_slice() != [*player, *destroyable, *regeneration, *optional]
        || *region_maximum != MAXIMUM_BOUNDED_ITEMS
        || *extremum_maximum != MAXIMUM_BOUNDED_ITEMS
        || *filter_maximum != MAXIMUM_BOUNDED_ITEMS
        || *item_bound != MAXIMUM_BOUNDED_ITEMS
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "typed extremal destruction operands",
        ));
    }
    let creature = catalog
        .registries
        .card_types
        .id_for(PermanentType::Creature.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            super::super::SemanticTokenKind::CardType,
        ))?;
    let mut output = TokenBuilder::default();
    if append_simple_trigger_prefix(&mut output, catalog, face, ability, trigger)?
        != SimpleTriggerContext::ControllerUpkeep
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "controller-upkeep extremal destruction",
        ));
    }
    output.text(", destroy the ");
    output.token(RulesTextToken::CardType(creature, TermCase::Lowercase));
    output.text(" with the least power. It can't be regenerated. If two or more ");
    output.token(RulesTextToken::CardType(creature, TermCase::Lowercase));
    output.text("s are tied for least power, you choose one of them.");
    Ok(output.finish())
}
