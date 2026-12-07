use vizier_rules::{
    IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, ProgramKind, ProposalKind, RegionKind,
    SelectorKind, ValueType,
};

use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, TargetPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerSubject,
};

use super::super::decode::ProgramDecoder;
use super::super::fragments::TokenBuilder;
use super::super::token::{RulesTextErrorKind, RulesTextToken};
use super::{SimpleTriggerContext, append_simple_trigger_prefix, number};

pub(crate) fn render_source_entry_controller_damage(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "entry trigger definition",
        ))?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.subject != TriggerSubject::Source
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.object_filter
            != Some(TargetPredicate::PermanentTypes(vec![
                catalog.registries.card_types.id_for("Creature").ok_or(
                    RulesTextErrorKind::InvalidProgramShape("creature card type"),
                )?,
            ]))
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source creature entry trigger",
        ));
    }
    let decoder = ProgramDecoder::new(
        ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "entry damage resolution program",
            ))?,
    )?;
    let [player, amount] = decoder.proposal(ProposalKind::Damage)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "entry controller damage proposal",
        ));
    };
    decoder.require_player_parameter(*player)?;
    let mut output = TokenBuilder::default();
    output.text("When this creature enters, it deals ");
    output.token(number(decoder.number(*amount)?));
    output.text(" damage to you.");
    Ok(output.finish())
}

pub(crate) fn render_source_tap_controller_and_creature_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "tap trigger definition",
        ))?;
    let mut prefix = TokenBuilder::default();
    if append_simple_trigger_prefix(&mut prefix, catalog, face, ability, trigger)?
        != SimpleTriggerContext::SourceTapped
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source tap trigger prefix",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "tap damage resolution program",
        ))?;
    let decoder = ProgramDecoder::new(program)?;
    let [controller] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "tap damage controller parameter",
        ));
    };
    let [
        Operation::ConstInt {
            out: player_damage, ..
        },
        Operation::ConstInt {
            out: creature_damage,
            ..
        },
        Operation::ResolveRegion {
            out: battlefield,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::ConstInt {
            out: type_mask,
            value: creature_type_mask,
        },
        Operation::Select {
            out: creatures,
            selector: SelectorKind::ObjectsInRegionByCardType,
            inputs: creature_selection_inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Select {
            out: controlled_creatures,
            selector: SelectorKind::ObjectsInSetControlledByPlayer,
            inputs: controller_selection_inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Simultaneous {
            maximum,
            operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "simultaneous tap damage",
        ));
    };
    if program.kind != ProgramKind::TriggerResolution
        || !program.captures.is_empty()
        || controller.value_type != ValueType::Player
        || *creature_type_mask != i64::from(crate::PermanentType::Creature.runtime_bit())
        || creature_selection_inputs.as_slice() != [*battlefield, *type_mask]
        || controller_selection_inputs.as_slice() != [*creatures, *controller]
        || *maximum != MAXIMUM_BOUNDED_ITEMS + 1
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "controller creature selection",
        ));
    }
    let [
        Operation::ProposeEvent {
            kind: player_kind,
            inputs: player_inputs,
        },
        Operation::ForEach {
            collection,
            item,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations: foreach_operations,
        },
    ] = operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "tap controller and creature damage operands",
        ));
    };
    let [player, player_amount] = player_inputs.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "tap controller damage operands",
        ));
    };
    let [
        Operation::ProposeEvent {
            kind: creature_kind,
            inputs: creature_inputs,
        },
    ] = foreach_operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "tap creature damage operands",
        ));
    };
    let [creature, creature_amount] = creature_inputs.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "tap creature damage inputs",
        ));
    };
    if *player_kind != ProposalKind::Damage
        || *creature_kind != ProposalKind::Damage
        || player != controller
        || collection != controlled_creatures
        || creature != item
        || player_amount != player_damage
        || creature_amount != creature_damage
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "tap controller damage recipient",
        ));
    }
    let amount = decoder.number(*player_amount)?;
    if decoder.number(*creature_amount)? != amount {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "matching controller and creature damage",
        ));
    }
    let mut output = prefix;
    output.text(", it deals ");
    output.token(number(amount));
    output.text(" damage to you and each creature you control.");
    Ok(output.finish())
}
