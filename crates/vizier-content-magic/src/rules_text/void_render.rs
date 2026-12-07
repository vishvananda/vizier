//! Decode Void's typed condition and its ordinary payloads; no Oracle sidecar.
use super::{RulesTextErrorKind, RulesTextToken, decode::ProgramDecoder, fragments::TokenBuilder};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, NumberExpr};
use vizier_rules::{Operation, Program, ProposalKind, QueryKind};

const CONDITION: &str =
    "if a nonland permanent left the battlefield this turn or a spell was warped this turn";
fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("void turn-history guard")
}

fn branches(program: &Program) -> Result<(&[Operation], &[Operation]), RulesTextErrorKind> {
    let [
        Operation::Query {
            out,
            kind: QueryKind::VoidCondition,
            inputs,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if out != condition || !inputs.is_empty() {
        return Err(invalid());
    }
    Ok((then_operations, else_operations))
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mechanic = &catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .ok_or_else(invalid)?
        .external_id;
    let mut out = TokenBuilder::default();
    if let Some(trigger) = &ability.trigger {
        let guard = trigger
            .condition_program
            .and_then(|id| catalog.program(id))
            .ok_or_else(invalid)?;
        let (yes, no) = branches(guard)?;
        if guard.kind != vizier_rules::ProgramKind::TriggerCondition
            || !yes.is_empty()
            || no != [Operation::Fail { code: 1 }]
        {
            return Err(invalid());
        }
        let mut ordinary = ability.clone();
        ordinary
            .trigger
            .as_mut()
            .ok_or_else(invalid)?
            .condition_program = None;
        if mechanic == "void.trigger" {
            out.text("Void — ");
        }
        super::trigger_render::append_simple_trigger_prefix(
            &mut out,
            catalog,
            face,
            &ordinary,
            ordinary.trigger.as_ref().ok_or_else(invalid)?,
        )?;
        out.text(format!(", {CONDITION}, "));
        out.extend(trigger_payload(catalog, face, ability)?);
    } else {
        let program = super::misc_render::resolution_program(catalog, ability)?;
        let (enhanced, normal) = branches(program)?;
        let normal = damage(program, normal)?;
        let enhanced = damage(program, enhanced)?;
        out.token(RulesTextToken::CardName(face.card_name));
        out.text(format!(" deals {normal} damage to any target.\n"));
        if mechanic == "void.instead" {
            out.text("Void — ");
        }
        out.token(RulesTextToken::CardName(face.card_name));
        out.text(format!(" deals {enhanced} damage instead {CONDITION}."));
    }
    Ok(out.finish())
}

fn damage(program: &Program, operations: &[Operation]) -> Result<i64, RulesTextErrorKind> {
    let [
        Operation::ValidateTarget {
            target,
            target_spec: 1,
        },
        Operation::ConstInt { out, value },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs,
        },
    ] = operations
    else {
        return Err(invalid());
    };
    if *value < 0
        || inputs.first() != Some(target)
        || inputs.len() != 2
        || inputs[1] != *out
        || !program.parameters.contains(&inputs[0])
    {
        return Err(invalid());
    }
    Ok(*value)
}

fn trigger_payload(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let decoder = ProgramDecoder::new(program)?;
    let mut out = TokenBuilder::default();
    if let Ok([player, count]) = decoder.unique_proposal(ProposalKind::Draw) {
        decoder.require_player_parameter(*player)?;
        let count = decoder.integer(*count)?;
        if let Ok([recipient, loss]) = decoder.unique_proposal(ProposalKind::LifeChange) {
            if player != recipient {
                return Err(invalid());
            }
            let loss = decoder
                .integer(*loss)?
                .checked_neg()
                .filter(|loss| *loss > 0)
                .ok_or_else(invalid)?;
            out.text("you draw ");
            out.text(if count == 1 {
                "a card".to_owned()
            } else {
                format!("{count} cards")
            });
            out.text(format!(" and lose {loss} life."));
        } else {
            out.text(if count == 1 {
                "draw a card.".to_owned()
            } else {
                format!("draw {count} cards.")
            });
        }
    } else {
        let change = decoder.counter_change()?;
        let Some(NumberExpr::Constant(amount)) = change.amount else {
            return Err(invalid());
        };
        if amount <= 0 {
            return Err(invalid());
        }
        out.text("put ");
        out.text(if amount == 1 {
            super::fragments::counter_indefinite_article(change.counter).to_owned()
        } else {
            format!("{amount} ")
        });
        out.token(RulesTextToken::Counter(change.counter));
        out.text(if amount == 1 { " on " } else { "s on " });
        out.extend(super::fragments::object_subject(catalog, face, false));
        out.text(".");
    }
    Ok(out.finish())
}
