//! Decode Airbend's target and optional trigger from its typed program.
use super::fragments::{TokenBuilder, target_phrase};
use super::token::{RulesTextErrorKind, RulesTextToken, TermCase};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, TargetGroupDefinition, TriggerEventKind,
    TriggerSubject,
};
use vizier_rules::{ActionKind, Operation};

fn has_airbend(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| match operation {
        Operation::ApplyAction {
            kind: ActionKind::Airbend,
            ..
        } => true,
        Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } => {
            has_airbend(operations)
        }
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => has_airbend(then_operations) || has_airbend(else_operations),
        _ => false,
    })
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("airbend instruction");
    let program = catalog
        .program(ability.programs.resolution.ok_or_else(invalid)?)
        .ok_or_else(invalid)?;
    if !has_airbend(&program.operations) {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    if let Some(trigger) = &ability.trigger {
        if trigger.event == TriggerEventKind::BecomesTarget
            && trigger.subject == TriggerSubject::Any
            && trigger.exclude_source
            && ability.targets.is_empty()
        {
            let predicate = trigger.object_filter.clone().ok_or_else(invalid)?;
            output.text("Whenever another ");
            output.extend(target_phrase(
                catalog,
                &TargetGroupDefinition {
                    maximum_source_counter: None,
                    minimum: 1,
                    maximum: 1,
                    distinct: true,
                    chooser: crate::TargetChooser::AbilityController,
                    predicate,
                },
            )?);
            output
                .text(" becomes the target of a spell or ability, you may airbend that creature.");
            return Ok(output.finish());
        }
        let mut prefix = TokenBuilder::default();
        if super::trigger_render::append_simple_trigger_prefix(
            &mut prefix,
            catalog,
            face,
            ability,
            trigger,
        )? != super::trigger_render::SimpleTriggerContext::SourceEnters
        {
            return Err(invalid());
        }
        if let Some(equipment) = catalog.registries.subtypes.id_for("Equipment")
            && face.type_line.subtypes.contains(&equipment)
        {
            output.text("When this ");
            output.token(RulesTextToken::Subtype(equipment, TermCase::Canonical));
            output.text(" enters");
        } else {
            output.extend(prefix.finish());
        }
        output.text(", airbend ");
    } else {
        output.text("Airbend ");
    }
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    if target.minimum == 0 {
        output.text(match target.maximum {
            1 => "up to one ",
            2 => "up to two ",
            _ => return Err(invalid()),
        });
    }
    output.text("target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(".");
    Ok(output.finish())
}
