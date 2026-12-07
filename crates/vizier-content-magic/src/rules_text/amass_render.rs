//! Native rules-text decoding for the shared typed amass action.

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog, NumberExpr,
    TriggerControllerScope, TriggerEventKind, TriggerSubject,
};
use vizier_rules::{ActionKind, Operation};

use super::super::fragments::TokenBuilder;
use super::super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};

pub(super) fn supports(mechanic: &str) -> bool {
    matches!(
        mechanic,
        "object.amass"
            | "object.amass.reminder"
            | "object.amass.treasure_reminder"
            | "object.amass.treasure_reminder.reminder"
            | "object.amass_after_counter"
            | "object.amass_after_counter.reminder"
    )
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape("amass program"))?;
    let (amount, subtype) = decode_amass(program)?;
    let subtype_id = catalog
        .registries
        .subtypes
        .id_for(&subtype)
        .ok_or(RulesTextErrorKind::InvalidProgramShape("amass subtype"))?;
    let army_id = catalog
        .registries
        .subtypes
        .id_for("Army")
        .ok_or(RulesTextErrorKind::InvalidProgramShape("Army subtype"))?;
    let mut army_tokens = ability.token_definitions.iter().filter_map(|token_id| {
        catalog.token(*token_id).filter(|token| {
            token.type_line.subtypes.contains(&army_id)
                && token.type_line.subtypes.contains(&subtype_id)
        })
    });
    let _token = army_tokens
        .next()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "amass token definition",
        ))?;
    if army_tokens.next().is_some() || amount == 0 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "amass token characteristics",
        ));
    }
    let mechanic = catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .map(|entry| entry.external_id.as_str())
        .ok_or(RulesTextErrorKind::InvalidProgramShape("amass mechanic"))?;
    let mut output = TokenBuilder::default();
    if let Some(prefix) =
        super::amass_composed_render::render_prefix(catalog, face, ability, program, mechanic)?
    {
        output.extend(prefix);
        output.text("\n");
    }
    if let Some(trigger) = &ability.trigger {
        match (trigger.event, trigger.subject, trigger.controller_scope) {
            (TriggerEventKind::ZoneChange, TriggerSubject::Source, _)
                if trigger.from_zone == Some(AbilityZone::Battlefield)
                    && trigger.to_zone == Some(AbilityZone::Graveyard) =>
            {
                output.text("When this creature dies, ");
            }
            (
                TriggerEventKind::AttackersDeclared,
                TriggerSubject::Any,
                TriggerControllerScope::SourceController,
            ) => {
                output.text("Whenever you attack, ");
            }
            _ => return Err(RulesTextErrorKind::InvalidProgramShape("amass trigger")),
        }
    } else if output.is_empty()
        && ability.kind == AbilityKind::Spell
        && mechanic.starts_with("object.amass_after_counter")
    {
        output.text("Counter target spell.\n");
    } else if ability.kind == AbilityKind::Activated {
        output.extend(super::super::fragments::ability_activation_prefix(
            catalog, face, ability,
        )?);
    } else if ability.kind != AbilityKind::Spell {
        return Err(RulesTextErrorKind::InvalidProgramShape("amass spell"));
    }
    output.text(if ability.trigger.is_some() {
        "amass "
    } else {
        "Amass "
    });
    output.text(format!("{subtype}s {amount}."));
    if mechanic.ends_with(".reminder") {
        append_reminder(&mut output, &subtype, amount);
    }
    Ok(output.finish())
}

fn decode_amass(program: &vizier_rules::Program) -> Result<(u16, String), RulesTextErrorKind> {
    let amount = program.operations.iter().find_map(|operation| match operation {
        Operation::ConstInt { out, value } if program.operations.iter().any(|operation| {
            matches!(operation, Operation::ApplyAction { kind: ActionKind::Amass, inputs, .. } if inputs.get(1) == Some(out))
        }) => u16::try_from(*value).ok(),
        _ => None,
    });
    let subtype = program.operations.iter().find_map(|operation| match operation {
        Operation::ConstSubtype { out, value } if program.operations.iter().any(|operation| {
            matches!(operation, Operation::ApplyAction { kind: ActionKind::Amass, inputs, .. } if inputs.get(2) == Some(out))
        }) => Some(value.clone()),
        _ => None,
    });
    amount
        .zip(subtype)
        .ok_or(RulesTextErrorKind::InvalidProgramShape("amass action"))
}

fn append_reminder(output: &mut TokenBuilder, subtype: &str, amount: u16) {
    output.text(" (Put ");
    if amount == 1 {
        output.text("a +1/+1 counter");
    } else {
        output.token(RulesTextToken::Number(NumberToken {
            expression: NumberExpr::Constant(i64::from(amount)),
            style: NumberStyle::Word,
        }));
        output.text(" +1/+1 counters");
    }
    let article = if subtype.starts_with(['A', 'E', 'I', 'O', 'U']) {
        "an"
    } else {
        "a"
    };
    output.text(format!(" on an Army you control. It's also {article} {subtype}. If you don't control an Army, create a 0/0 black {subtype} Army creature token first.)"));
}
