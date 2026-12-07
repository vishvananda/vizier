//! Render only the canonical bound-count program, never retained Oracle prose.
use super::{
    fragments::{TokenBuilder, source_subject},
    token::{RulesTextErrorKind, RulesTextToken},
};
use crate::draw_life_program::{self, Count};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, ManaColor, SubtypeId,
    TargetChooser, TargetGroupDefinition, TargetPredicate,
};
use vizier_rules::{Operation, QueryKind};

fn render_with_prefix(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    converge: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("bound draw and life loss");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if !ability.targets.is_empty() {
        if converge
            || ability.kind != AbilityKind::Spell
            || !matches!(
                ability.targets.as_slice(),
                [TargetGroupDefinition {
                    maximum_source_counter: None,
                    minimum: 1,
                    maximum: 1,
                    predicate: TargetPredicate::Player,
                    distinct: true,
                    chooser: TargetChooser::AbilityController,
                }]
            )
            || *program != draw_life_program::targeted_chosen_x()
        {
            return Err(invalid());
        }
        let mut output = TokenBuilder::default();
        super::fragments::append_spell_additional_costs(catalog, &mut output, ability)?;
        output.text("Target player draws X cards and loses X life.");
        return Ok(output.finish());
    }
    let (count, binding) = match program.operations.as_slice() {
        [Operation::Query { kind: QueryKind::OwnedCommandersOnBattlefieldOrCommand, .. }, ..] => (
            Count::CommanderManaValue,
            ", where X is the mana value of a commander you own on the battlefield or in the command zone.".to_owned(),
        ),
        [
            Operation::ConstInt { value, .. },
            Operation::Query {
                kind: QueryKind::ControllerDevotion,
                ..
            },
            ..,
        ] => {
            let color = ManaColor::from_runtime_bit(u8::try_from(*value).map_err(|_| invalid())?)
                .ok_or_else(invalid)?;
            let color_name = match color {
                ManaColor::White => "white",
                ManaColor::Blue => "blue",
                ManaColor::Black => "black",
                ManaColor::Red => "red",
                ManaColor::Green => "green",
                ManaColor::Colorless => return Err(invalid()),
            };
            (
                Count::Devotion(color),
                format!(", where X is your devotion to {color_name}."),
            )
        }
        [
            Operation::ConstInt { value, .. },
            Operation::Query {
                kind: QueryKind::ControlledPermanentCount,
                ..
            },
            ..,
        ] => {
            if *value == -1 {
                (
                    Count::Creatures(None),
                    ", where X is the number of creatures you control.".to_owned(),
                )
            } else {
                let id = SubtypeId::from_index(u32::try_from(*value).map_err(|_| invalid())?);
                let name = &catalog
                    .registries
                    .subtypes
                    .get(id)
                    .ok_or_else(invalid)?
                    .external_id;
                (
                    Count::Creatures(Some(id)),
                    format!(
                        ", where X is the number of {} you control.",
                        match name.as_str() {
                            "Elf" => "Elves".to_owned(),
                            "Dwarf" => "Dwarves".to_owned(),
                            "Wolf" => "Wolves".to_owned(),
                            "Mouse" => "Mice".to_owned(),
                            "Merfolk" | "Sheep" => name.clone(),
                            _ => format!("{name}s"),
                        }
                    ),
                )
            }
        }
        [
            Operation::Query {
                kind: QueryKind::SpellManaColorsSpent,
                ..
            },
            ..,
        ] => (
            Count::ManaColorsSpent,
            ", where X is the number of colors of mana spent to cast this spell.".to_owned(),
        ),
        _ => (Count::ChosenX, ".".to_owned()),
    };
    if *program != draw_life_program::program(count, program.kind) {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    if converge {
        output.text("Converge — ");
    }
    if ability.kind == AbilityKind::Triggered {
        let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
        if trigger.subject != crate::TriggerSubject::Source
            || trigger.to_zone != Some(crate::AbilityZone::Battlefield)
        {
            return Err(invalid());
        }
        output.text("When ");
        output.extend(source_subject(catalog, face, ability, false));
        output.text(" enters, you draw X cards and you lose X life");
    } else {
        super::fragments::append_spell_additional_costs(catalog, &mut output, ability)?;
        output.text("You draw X cards and you lose X life");
    }
    output.text(binding);
    Ok(output.finish())
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_with_prefix(catalog, face, ability, false)
}

pub(super) fn render_converge(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_with_prefix(catalog, face, ability, true)
}
