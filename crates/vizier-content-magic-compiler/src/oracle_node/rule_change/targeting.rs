//! "Can't be the target of nongreen spells or abilities from nongreen sources"
//! (rules 115.4 and 702.11b). The program states which stack objects the rule
//! keeps out, and describes their sources.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{Operation, Program, ProgramKind, ProhibitedAct, TargetedBy};

use crate::gather::Gather as _;
use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::Lowering;
use crate::oracle_node::filter::{self, Input, Reads};

/// The terms of one "can't be the target of" filter.
#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one term that the filter can state"
)]
struct Terms {
    spell: bool,
    not_spell: bool,
    ability: bool,
    opponents: bool,
    source: Vec<ir::ObjectFilter>,
}

impl Terms {
    fn read(&mut self, term: &ir::ObjectFilter) {
        if matches!(term, ir::ObjectFilter::OnStack(ir::StackTrait::Spell)) {
            self.spell = true;
        } else if let ir::ObjectFilter::Not(inner) = term
            && matches!(
                inner.as_ref(),
                ir::ObjectFilter::OnStack(ir::StackTrait::Spell)
            )
        {
            self.not_spell = true;
        } else if let ir::ObjectFilter::AbilityOf(source) = term {
            self.ability = true;
            if let ir::ObjectFilter::AllOf(parts) = source.as_ref() {
                self.source.extend(parts.iter().cloned());
            } else {
                self.source.push(source.as_ref().clone());
            }
        } else if let ir::ObjectFilter::ControlledBy(ir::PlayerSet::OpponentsOf(
            ir::PlayerRef::AbilityController,
        )) = term
        {
            self.opponents = true;
        } else {
            self.source.push(term.clone());
        }
    }
}

/// The program of a targeting rule, or `None` for every other rule and for a
/// filter that this rule cannot state exactly.
pub(in crate::oracle_node) fn lower(
    lowering: &mut Lowering,
    rule: &ir::RuleChange,
) -> Option<Program> {
    let ir::RuleChange::Prohibit(ir::ObjectAction::BeTargeted(written)) = rule else {
        return None;
    };
    let mut terms = Terms::default();
    if let ir::ObjectFilter::AllOf(parts) = written {
        for part in parts {
            terms.read(part);
        }
    } else {
        terms.read(written);
    }
    let abilities = terms.ability || terms.not_spell;
    if terms.spell && abilities {
        return None;
    }
    let by = TargetedBy {
        spells: !abilities,
        abilities: !terms.spell,
        opponents: terms.opponents,
    };
    // A quality without "spell" or "ability of" does not say whether it is
    // one of the stack object or of its source.
    if !terms.source.is_empty() && !terms.spell && !abilities {
        return None;
    }
    let mut scope = Scope::default();
    let (predicate, inputs) = if terms.source.is_empty() {
        (None, Vec::new())
    } else {
        let described: ir::ObjectFilter = if terms.source.len() == 1 {
            terms.source.pop()?
        } else {
            ir::ObjectFilter::AllOf(terms.source.into_iter().gather())
        };
        let lowered = lowering.trial(|lowering| {
            filter::lower_reading(lowering, &mut scope, Reads::default(), &described)
        })?;
        let words = lowered
            .inputs
            .iter()
            .all(|input| matches!(input, Input::Subtype(_)));
        if !words {
            return None;
        }
        let predicate = lowered.predicate?;
        let inputs =
            lowering.trial(|lowering| filter::registers(lowering, &mut scope, lowered.inputs))?;
        (Some(predicate), inputs)
    };
    scope.emitter.push(Operation::EmitProhibition {
        act: ProhibitedAct::BeTargeted(by),
        predicate,
        inputs,
    });
    let program = scope.emitter.finish(ProgramKind::ContinuousContribution);
    // The decoder holds what the engine can read.
    vizier_content_magic::decode_static_operation(&program)
        .is_ok()
        .then_some(program)
}
