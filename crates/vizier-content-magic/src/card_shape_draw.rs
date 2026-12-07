//! Exact one-card controller draw shapes, including a single targeted primary effect.

use std::collections::BTreeSet;

use vizier_rules::{Operation, ValueType};

use crate::{
    AbilityDefinition, AbilityKind, AbilityPrograms, AbilityTrait, AbilityZone, DefinitionCatalog,
    decode_spell_damage_any_target, decode_spell_pump_target,
};

/// The draw count and the targeting context of its complete spell resolution.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SpellDraw {
    pub count: i64,
    pub power: Option<i64>,
    pub toughness: Option<i64>,
    pub damage: Option<i64>,
}

/// Decode the whole compiled spell, without consulting source text or changing its programs.
#[must_use]
pub fn decode_spell_draw(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<SpellDraw> {
    if ability.kind != AbilityKind::Spell
        || !crate::ability_contract::unstaged_metadata(ability)
        || ability.active_zones.zones.as_slice() != [AbilityZone::Stack]
        || ability.traits != BTreeSet::from([AbilityTrait::SpellAbility])
        || ability.trigger.is_some()
        || !ability.static_contributions.is_empty()
    {
        return None;
    }
    let resolution = ability.programs.resolution?;
    let program = catalog.program(resolution)?;
    let mut result = SpellDraw {
        count: 1,
        power: None,
        toughness: None,
        damage: None,
    };
    if ability.targets.is_empty() {
        return (ability.captures.is_empty()
            && ability.programs
                == AbilityPrograms {
                    resolution: Some(resolution),
                    ..AbilityPrograms::default()
                }
            && *program
                == vizier_content_text::draw_program(
                    vizier_content_text::IntegerOperand::Constant(1),
                    None,
                ))
        .then_some(result);
    }
    let (primary, 1) = crate::rules_text::split_trailing_controller_draw(program)? else {
        return None;
    };
    // The draw's player is the controller parameter after the primary's one target,
    // never a targeted player or an independently chosen recipient.
    let Operation::ProposeEvent { inputs, .. } = &program.operations[program.operations.len() - 2]
    else {
        return None;
    };
    let (controller, primary_parameters) = program.parameters.split_last()?;
    if controller.value_type != ValueType::Player
        || inputs[0] != *controller
        || primary.parameters.as_slice() != primary_parameters
    {
        return None;
    }
    let mut scratch = catalog.clone();
    scratch.programs[resolution.index() as usize] = primary;
    if let Some(pump) = decode_spell_pump_target(&scratch, ability) {
        result.power = Some(pump.power);
        result.toughness = Some(pump.toughness);
    } else {
        let damage = decode_spell_damage_any_target(&scratch, ability)?;
        if !ability.captures.is_empty() {
            return None;
        }
        result.damage = Some(damage.amount);
    }
    Some(result)
}
