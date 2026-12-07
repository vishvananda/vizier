//! Decode origin-filtered effects from their complete typed contracts.
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, CounterKind, DefinitionCatalog, TriggerObservationCondition,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("non-hand cast contract");
    let mechanic = catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .ok_or_else(invalid)?
        .external_id
        .as_str();
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let form = mechanic.split_once('.').ok_or_else(invalid)?.1;
    let mut output = super::fragments::TokenBuilder::default();
    if mechanic.starts_with("paradox.") {
        output.text("Paradox — ");
    }
    match form {
        "draw" => {
            if program != &crate::paradox_program::draw(program.kind) {
                return Err(invalid());
            }
            output.text("Draw a card for each spell you've cast this turn from anywhere other than your hand.");
        }
        "damage" => {
            let selector = crate::mass_damage_program::MassDamageSelector {
                permanent_types: vec![crate::PermanentType::Creature],
                required_subtypes: vec![],
                excluded_subtypes: Vec::new(),
                keyword: None,
                attacking: false,
                players: true,
            };
            if program
                != &crate::mass_damage_program::opponents(
                    crate::mass_damage_program::program(
                        &crate::paradox_program::count_plus_one(),
                        &selector,
                    ),
                    true,
                )
            {
                return Err(invalid());
            }
            super::numeric_render::append_damage_source(&mut output, catalog, face, ability);
            output.text(" deals X damage to each opponent and each creature they control, where X is 1 plus the number of spells you've cast from anywhere other than your hand this turn.");
        }
        "effect" | "counters" => {
            let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
            if trigger.observation_condition
                != Some(TriggerObservationCondition::SpellCastOutsideHand)
            {
                return Err(invalid());
            }
            if form == "effect" {
                let tokens = super::misc_render::render_token_creation(catalog, face, ability)?;
                output.extend(tokens);
            } else {
                let Some(vizier_rules::Operation::ConstInt { value, .. }) =
                    program.operations.first()
                else {
                    return Err(invalid());
                };
                let counter = CounterKind::from_runtime_tag(*value).ok_or_else(invalid)?;
                if program != &crate::paradox_program::double_source_counters(counter, program.kind)
                {
                    return Err(invalid());
                }
                super::trigger_render::append_spell_cast_prefix(&mut output, catalog, trigger)?;
                output.text(", double the number of ");
                output.text(counter.source_name());
                output.text(" counters on ");
                output.extend(super::fragments::object_subject(catalog, face, false));
                output.text(".");
            }
        }
        _ => return Err(invalid()),
    }
    Ok(output.finish())
}
