//! "All Walls able to block this creature do so" and "must be blocked by a
//! Dalek if able" (rule 509.1c): requirements about the creatures that a
//! predicate of the attacker's rule describes.

#![forbid(clippy::wildcard_enum_match_arm)]

use crate::game::MagicEngine;
use crate::state::{ObjectReference, RuleQueryKind, TypedValue};
use vizier_content_magic::{BlockOperand, RuleOperand, StaticRestriction};
use vizier_core::ObjectId;
use vizier_rules::{ObjectPredicate, ProhibitedAct};

/// One described requirement of an attacker.
pub(super) struct Requirement {
    /// Each matching creature is its own requirement. Else one matching
    /// blocker meets it.
    pub(super) each: bool,
    predicate: ObjectPredicate,
    operands: Vec<BlockOperand>,
}

impl Requirement {
    /// Whether the rule describes this blocker. A predicate that cannot be
    /// read requires nothing.
    pub(super) fn describes(&self, engine: &MagicEngine, blocker: ObjectId) -> bool {
        !crate::game::unblockable::allows_other(
            engine.rules_query(),
            &self.predicate,
            &self.operands,
            blocker,
        )
    }
}

/// The described requirements of the members of one band. Work: one read of
/// the rules of each member and one pass over the active effects.
pub(super) fn requirements(engine: &MagicEngine, members: &[ObjectId]) -> Vec<Requirement> {
    let mut found = timed(engine, members);
    found.extend(stated(engine, members));
    found
}

/// The requirements that resolved effects put on these attackers. "Your" is
/// the controller of the effect.
fn timed(engine: &MagicEngine, members: &[ObjectId]) -> Vec<Requirement> {
    engine
        .state
        .active_effects()
        .filter(|(_, effect)| {
            super::effect_is_query(
                engine,
                effect,
                RuleQueryKind::Requirement,
                crate::game::unblockable::TIMED_BLOCK_REQUIREMENT,
            ) && matches!(
                effect.captured.as_slice(),
                [TypedValue::Object(ObjectReference::Live(object))] if members.contains(object)
            )
        })
        .filter_map(|(_, effect)| {
            let program = engine.pack.catalog().program(effect.program)?;
            let requirement = vizier_content_magic::decode_timed_block_requirement(program)?;
            let operands = requirement
                .operands
                .into_iter()
                .map(|operand| match operand {
                    RuleOperand::Word(word) => Some(BlockOperand::Word(word)),
                    RuleOperand::Number(number) => Some(BlockOperand::Number(number)),
                    RuleOperand::You => effect.controller.map(BlockOperand::Player),
                    RuleOperand::ChosenPlayer
                    | RuleOperand::SourcePower
                    | RuleOperand::SourceToughness
                    | RuleOperand::HostPower
                    | RuleOperand::HostToughness
                    | RuleOperand::Source
                    | RuleOperand::Counted { .. } => None,
                })
                .collect::<Option<Vec<_>>>()?;
            Some(Requirement {
                each: requirement.each,
                predicate: requirement.blockers,
                operands,
            })
        })
        .collect()
}

fn stated(engine: &MagicEngine, members: &[ObjectId]) -> Vec<Requirement> {
    members
        .iter()
        .flat_map(|member| engine.static_restrictions(*member).unwrap_or_default())
        .filter_map(|restriction| {
            if let StaticRestriction::DescribedBlock {
                act: ProhibitedAct::RequireBlockBy { each },
                predicate,
                operands,
            } = restriction
            {
                Some(Requirement {
                    each,
                    predicate,
                    operands,
                })
            } else {
                None
            }
        })
        .collect()
}

/// The requirements about each described creature that a block of this band
/// by `blocker` meets.
pub(super) fn each_count(engine: &MagicEngine, blocker: ObjectId, members: &[ObjectId]) -> usize {
    requirements(engine, members)
        .iter()
        .filter(|requirement| requirement.each && requirement.describes(engine, blocker))
        .count()
}

/// The requirements about one described creature that `blocker` can meet
/// against this band.
pub(super) fn one_count(engine: &MagicEngine, blocker: ObjectId, members: &[ObjectId]) -> usize {
    requirements(engine, members)
        .iter()
        .filter(|requirement| !requirement.each && requirement.describes(engine, blocker))
        .count()
}
