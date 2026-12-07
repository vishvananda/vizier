//! Render ferocious from typed guards, without retaining Oracle strings.
use super::{
    fragments::TokenBuilder,
    token::{RulesTextErrorKind, RulesTextToken},
};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, NumberExpr, StaticOperation,
    TriggerObservationCondition,
};
use vizier_rules::{Operation, ProposalKind, ValueType};

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("ferocious power guard")
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if let Some(activation) = &ability.activation {
        let renderer = super::RulesTextRenderer::new(catalog, crate::ReminderPolicy::None);
        let mana = renderer.decode_mana(ability)?;
        let kind = mana.kind.ok_or_else(invalid)?;
        if mana.amount <= 0 {
            return Err(invalid());
        }
        let mut out = TokenBuilder::default();
        out.text("Ferocious — ");
        out.extend(super::fragments::ability_activation_prefix(
            catalog, face, ability,
        )?);
        out.text("Add ");
        for _ in 0..mana.amount {
            out.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Kind(kind)));
        }
        out.text(".");
        out.extend(super::fragments::activation_suffix(
            catalog, face, activation,
        ));
        return Ok(out.finish());
    }
    if let Some(trigger) = &ability.trigger {
        let Some(TriggerObservationCondition::ControllerControlsCreaturePowerAtLeast(threshold)) =
            trigger.observation_condition
        else {
            return Err(invalid());
        };
        if trigger.event != crate::TriggerEventKind::AttackersDeclared
            || trigger.subject != crate::TriggerSubject::Source
            || trigger.condition_program.is_some()
            || trigger.intervening_condition.is_some()
            || !ability.targets.is_empty()
        {
            return Err(invalid());
        }
        let program = super::misc_render::resolution_program(catalog, ability)?;
        let player = program
            .parameters
            .iter()
            .find(|p| p.value_type == ValueType::Player)
            .ok_or_else(invalid)?;
        let amount = life_amount(
            &program.operations[..program.operations.len().saturating_sub(1)],
            *player,
        )?;
        let mut out = TokenBuilder::default();
        out.text("Ferocious — Whenever ");
        out.extend(super::fragments::object_subject(catalog, face, false));
        out.text(format!(" attacks while you control a creature with power {threshold} or greater, you gain {amount} life."));
        return Ok(out.finish());
    }
    if let Some(program) = ability
        .programs
        .replacement
        .and_then(|id| catalog.program(id))
    {
        let StaticOperation::EntersWithCountersIfControllerCreaturePowerAtLeast {
            counter,
            count,
            threshold,
        } = crate::decode_static_operation(program).map_err(|_| invalid())?
        else {
            return Err(invalid());
        };
        let mut tokens = super::static_render::render_entry_counters(
            catalog,
            face,
            counter,
            &NumberExpr::Constant(i64::from(count)),
        );
        let Some(RulesTextToken::Text(last)) = tokens.last_mut() else {
            return Err(invalid());
        };
        *last = last.strip_suffix('.').ok_or_else(invalid)?.to_owned()
            + &format!(" if you control a creature with power {threshold} or greater.");
        tokens.insert(0, RulesTextToken::Text("Ferocious — ".into()));
        return Ok(tokens);
    }
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let (threshold, enhanced, normal) =
        crate::static_program::ferocious::guard(&program.operations).ok_or_else(invalid)?;
    let player = *program
        .parameters
        .iter()
        .find(|p| p.value_type == ValueType::Player)
        .ok_or_else(invalid)?;
    let Operation::Query { inputs, .. } = &program.operations[1] else {
        return Err(invalid());
    };
    if inputs[0] != player {
        return Err(invalid());
    }
    let base = life_amount(normal, player)?;
    let enhanced = life_amount(enhanced, player)?;
    let mut out = TokenBuilder::default();
    out.text(format!("You gain {base} life.\nFerocious — You gain {enhanced} life instead if you control a creature with power {threshold} or greater."));
    Ok(out.finish())
}

fn life_amount(
    operations: &[Operation],
    player: vizier_rules::Register,
) -> Result<i64, RulesTextErrorKind> {
    let [
        Operation::ConstInt { out: amount, value },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs,
        },
    ] = operations
    else {
        return Err(invalid());
    };
    (inputs == &[player, *amount])
        .then_some(*value)
        .ok_or_else(invalid)
}
