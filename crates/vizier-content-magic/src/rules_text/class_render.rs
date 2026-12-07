//! Class actions and triggers rendered only from typed metadata and IR.
use super::{
    decode::ProgramDecoder,
    fragments::{TokenBuilder, ability_activation_prefix, effect_recipient, number},
    token::{NumberStyle, RulesTextErrorKind, RulesTextToken},
};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, NumberExpr, TriggerEventKind,
};
use vizier_rules::{ActionKind, Operation, ProposalKind};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape("Class program"))?;
    let mut output = TokenBuilder::default();
    if ability.kind == AbilityKind::Activated {
        let [
            Operation::ValidateTarget {
                target,
                target_spec: vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC,
            },
            Operation::ConstInt { out, value },
            Operation::ApplyAction {
                kind: ActionKind::AdvanceClassLevel,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] = program.operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "Class level action",
            ));
        };
        if inputs.as_slice() != [*target, *out] {
            return Err(RulesTextErrorKind::InvalidProgramShape("Class operands"));
        }
        output.extend(ability_activation_prefix(catalog, face, ability)?);
        output.text("Level ");
        output.token(number(*value, NumberStyle::Digits));
        return Ok(output.finish());
    }
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape("Class trigger"))?;
    match trigger.event {
        TriggerEventKind::ClassLevel(level) => {
            output.text("When this Class becomes level ");
            output.token(number(i64::from(level), NumberStyle::Digits));
            output.text(", ");
            let decoder = ProgramDecoder::new(program)?;
            let [_, count] = decoder.proposal(ProposalKind::Draw)? else {
                return Err(RulesTextErrorKind::InvalidProgramShape("Class draw"));
            };
            let NumberExpr::Constant(count) = decoder.number(*count)? else {
                return Err(RulesTextErrorKind::InvalidProgramShape("fixed Class draw"));
            };
            output.text("draw ");
            if count == 1 {
                output.text("a card.");
            } else {
                output.token(number(count, NumberStyle::Word));
                output.text(" cards.");
            }
        }
        TriggerEventKind::DrawCard => {
            let change = ProgramDecoder::new(program)?.counter_change()?;
            let Some(NumberExpr::Constant(amount)) = change.amount else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "draw counter amount",
                ));
            };
            output.text("Whenever you draw a card, put ");
            if amount == 1 {
                output.text("a ");
            } else {
                output.token(number(amount, NumberStyle::Word));
                output.text(" ");
            }
            output.token(RulesTextToken::Counter(change.counter));
            if amount != 1 {
                output.text("s");
            }
            output.text(" on ");
            output.extend(effect_recipient(catalog, face, ability, false)?);
            output.text(".");
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "Class trigger event",
            ));
        }
    }
    Ok(output.finish())
}
