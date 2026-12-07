//! Render an ordered sequence from typed proposals and their amount producers.

use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, TargetPredicate};
use vizier_rules::{Operation, ProposalKind, Register, ValueType};

use super::super::{
    RulesTextErrorKind, RulesTextToken,
    fragments::{TokenBuilder, append_spell_additional_costs},
};
use super::{CountBindings, CountedAmount, CountedSet, decode_proposal, invocation};

pub(in crate::rules_text) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let (bindings, mut operations) =
        invocation(program, Some(ValueType::Player)).ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Spell
        || (ability.targets.len() != usize::from(bindings.target.is_some()))
        || ability
            .targets
            .iter()
            .any(|target| target.predicate != TargetPredicate::Player)
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    append_spell_additional_costs(catalog, &mut output, ability)?;
    let mut previous = None;
    let mut count = 0;
    let mut has_count = false;
    let mut uses_source = false;
    let mut uses_target = false;
    while !matches!(operations, [Operation::Return]) {
        let (recipient, effect) =
            decode_step(catalog, &mut operations, bindings).ok_or_else(invalid)?;
        let targeted = Some(recipient) == bindings.target;
        uses_target |= targeted;
        if let Amount::Counted(amount) = &effect.amount {
            has_count = true;
            uses_source |= amount.0.any_set(CountedSet::excludes_source);
            uses_target |= amount.0.any_set(CountedSet::uses_player_target);
        }
        effect.append(&mut output, catalog, previous, targeted);
        previous = Some(targeted);
        count += 1;
    }
    if count < 2
        || !has_count
        || bindings.source.is_some() != uses_source
        || bindings.target.is_some() != uses_target
    {
        return Err(invalid());
    }
    output.text(".");
    Ok(output.finish())
}

struct Effect {
    kind: ProposalKind,
    amount: Amount,
}

enum Amount {
    Fixed(i64),
    Counted(CountedAmount),
}

fn decode_step(
    catalog: &DefinitionCatalog,
    operations: &mut &[Operation],
    bindings: CountBindings<'_>,
) -> Option<(Register, Effect)> {
    let (kind, inputs) = operations.iter().find_map(|operation| match operation {
        Operation::ProposeEvent { kind, inputs } => Some((*kind, inputs.as_slice())),
        _ => None,
    })?;
    let [recipient, _] = inputs else { return None };
    let recipient = *recipient;
    if !matches!(kind, ProposalKind::Draw | ProposalKind::LifeChange)
        || (recipient != bindings.controller && Some(recipient) != bindings.target)
    {
        return None;
    }
    let amount = match *operations {
        [
            Operation::ConstInt { out, value },
            Operation::ProposeEvent { inputs, .. },
            rest @ ..,
        ] if out.value_type == ValueType::Int
            && inputs.as_slice() == [recipient, *out]
            && (kind != ProposalKind::Draw || *value >= 0) =>
        {
            *operations = rest;
            Amount::Fixed(*value)
        }
        _ => Amount::Counted(decode_proposal(
            catalog, operations, bindings, kind, recipient,
        )?),
    };
    Some((recipient, Effect { kind, amount }))
}

impl Effect {
    fn append(
        self,
        output: &mut TokenBuilder,
        catalog: &DefinitionCatalog,
        previous_target: Option<bool>,
        targeted: bool,
    ) {
        let draw = self.kind == ProposalKind::Draw;
        let loss = matches!(self.amount, Amount::Fixed(value) if value < 0);
        if let Some(previous) = previous_target {
            output.text(", then ");
            if targeted != previous {
                output.text(if targeted { "target player " } else { "you " });
            }
        } else if targeted {
            output.text("Target player ");
        } else if !draw {
            output.text("You ");
        }
        let verb = match (draw, loss, targeted) {
            (true, _, true) => "draws ",
            (true, _, false) if previous_target.is_none() => "Draw ",
            (true, _, false) => "draw ",
            (false, true, true) => "loses ",
            (false, true, false) => "lose ",
            (false, false, true) => "gains ",
            (false, false, false) => "gain ",
        };
        output.text(verb);
        match self.amount {
            Amount::Fixed(1) if draw => output.text("a card"),
            Amount::Fixed(value) if draw => output.text(format!("{value} cards")),
            Amount::Fixed(value) => output.text(format!("{} life", value.unsigned_abs())),
            Amount::Counted(amount) if draw => amount.append_card_amount(output, catalog),
            Amount::Counted(amount) => amount.append_life_amount(output, catalog),
        }
    }
}

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("ordered player effects with counts")
}
