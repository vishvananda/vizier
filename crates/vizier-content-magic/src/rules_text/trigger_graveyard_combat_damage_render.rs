//! Decode combat damage life loss from its typed trigger and resolution program.

use crate::{
    AbilityDefinition, DefinitionCatalog, TargetPredicate, TriggerControllerScope,
    TriggerEventKind, TriggerSubject,
};
use vizier_rules::{
    Operation, ProgramKind, ProposalKind, QueryKind, RegionKind, Register, SelectorKind, ValueType,
};

use super::super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("combat graveyard life loss");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let damaged_player = Register::new(0, ValueType::Player);
    let controller = Register::new(1, ValueType::Player);
    let graveyard = Register::new(2, ValueType::Region);
    let type_bit = Register::new(3, ValueType::Int);
    let cards = Register::new(4, ValueType::ObjectSet);
    let count = Register::new(5, ValueType::Int);
    let loss = Register::new(6, ValueType::Int);
    let expected = [
        Operation::ResolveRegion {
            out: graveyard,
            kind: RegionKind::Graveyard,
            owner: Some(controller),
        },
        Operation::ConstInt {
            out: type_bit,
            value: i64::from(crate::PermanentType::Creature.runtime_bit()),
        },
        Operation::Select {
            out: cards,
            selector: SelectorKind::ObjectsInRegionByCardType,
            inputs: vec![graveyard, type_bit],
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Query {
            out: count,
            kind: QueryKind::ObjectSetSize,
            inputs: vec![cards],
        },
        Operation::CheckedNegate {
            out: loss,
            input: count,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: vec![damaged_player, loss],
        },
        Operation::Return,
    ];
    if !source_combat_damage_to_player(trigger, ability)
        || program.kind != ProgramKind::TriggerResolution
        || program.parameters != [damaged_player, controller]
        || program.operations != expected
    {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text(
        "Whenever this creature deals combat damage to a player, that player loses life equal to the number of creature cards in your graveyard."
            .to_owned(),
    )])
}

fn source_combat_damage_to_player(
    trigger: &crate::TriggerDefinition,
    ability: &AbilityDefinition,
) -> bool {
    trigger.event == TriggerEventKind::Damage
        && trigger.subject == TriggerSubject::SourceCombatDamage
        && trigger.object_filter == Some(TargetPredicate::Player)
        && trigger.controller_scope == TriggerControllerScope::Any
        && trigger.step.is_none()
        && trigger.from_zone.is_none()
        && trigger.to_zone.is_none()
        && trigger.condition_program.is_none()
        && trigger.intervening_condition.is_none()
        && trigger.captures.is_empty()
        && ability.targets.is_empty()
}

pub(super) fn render_fraction(
    catalog: &DefinitionCatalog,
    face: crate::AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("combat damage life fraction");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let program = super::super::misc_render::resolution_program(catalog, ability)?;
    let player = Register::new(0, ValueType::Player);
    let Some((Operation::Return, body)) = program.operations.split_last() else {
        return Err(invalid());
    };
    if !source_combat_damage_to_player(trigger, ability)
        || program.kind != ProgramKind::TriggerResolution
        || program.parameters != [player]
        || !program.captures.is_empty()
    {
        return Err(invalid());
    }
    let fraction = crate::decode_life_fraction(body, player).ok_or_else(invalid)?;
    let phrase =
        crate::life_fraction_phrase(fraction.divisor, fraction.rounding).ok_or_else(invalid)?;
    let mut output = vec![RulesTextToken::Text("Whenever ".to_owned())];
    output.extend(super::super::fragments::source_subject(
        catalog, face, ability, false,
    ));
    output.push(RulesTextToken::Text(format!(
        " deals combat damage to a player, that player loses {phrase}."
    )));
    Ok(output)
}
