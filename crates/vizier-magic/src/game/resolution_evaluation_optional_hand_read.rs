//! Admission of pure chooser-local evaluation instructions.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::game::MagicEngine;
use crate::state::{EvaluationValue, ProgramEvaluation, ZoneKind};
use vizier_core::PlayerId;

#[path = "resolution_evaluation_optional_hand_vocabulary.rs"]
mod vocabulary;
#[cfg(test)]
#[path = "resolution_evaluation_optional_hand_vocabulary_tests.rs"]
mod vocabulary_tests;

/// The pure interpreter cursor is checked at every instruction. New operations
/// must receive an explicit admission decision here before a root can run them.
#[derive(Debug)]
enum ReadKind<'a> {
    Pure,
    Query(vizier_rules::QueryKind),
    Region(vizier_rules::RegionKind, vizier_rules::Register),
    Selector(vizier_rules::SelectorKind, &'a [vizier_rules::Register]),
    Matching(
        &'a vizier_rules::ObjectPredicate,
        &'a [vizier_rules::Register],
        vizier_rules::Register,
    ),
    Action(vizier_rules::ActionKind),
    Decision(vizier_rules::DecisionKind),
    Refuse,
}

fn classify(operation: &vizier_rules::Operation) -> ReadKind<'_> {
    use vizier_rules::Operation;
    match operation {
        Operation::ConstInt { .. }
        | Operation::ConstBool { .. }
        | Operation::ConstDuration { .. }
        | Operation::ConstScheduleBoundary { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::ConstEntryValueDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::ConstSubtype { .. }
        | Operation::AsObjectSet { .. }
        | Operation::LoadCapture { .. }
        | Operation::ValidateTarget { .. }
        | Operation::Capture { .. }
        | Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CompareInt { .. }
        | Operation::CheckedDivide { .. }
        | Operation::CheckedNegate { .. }
        | Operation::CheckedMultiply { .. }
        | Operation::AsTarget { .. }
        | Operation::If { .. }
        | Operation::Return
        | Operation::Fail { .. } => ReadKind::Pure,
        Operation::Query { kind, .. } => ReadKind::Query(*kind),
        Operation::ResolveRegion { kind, out, .. } => ReadKind::Region(*kind, *out),
        Operation::Select {
            selector, inputs, ..
        } => ReadKind::Selector(*selector, inputs),
        Operation::SelectMatching {
            predicate,
            inputs,
            objects,
            ..
        } => ReadKind::Matching(predicate, inputs, *objects),
        Operation::ApplyAction { kind, .. } => ReadKind::Action(*kind),
        Operation::Choose { kind, .. } => ReadKind::Decision(*kind),
        Operation::SelectEntering { .. }
        | Operation::CountMoves { .. }
        | Operation::AggregateObjects { .. }
        | Operation::CalculateCost { .. }
        | Operation::PayCost { .. }
        | Operation::IntegerFunction { .. }
        | Operation::ProposeEvent { .. }
        | Operation::ProposeEventWithResult { .. }
        | Operation::ProposeZoneMoveThen { .. }
        | Operation::ReplaceDamage { .. }
        | Operation::NativeCall { .. }
        | Operation::EmitContribution { .. }
        | Operation::EmitSpellCostAdjustment { .. }
        | Operation::ChangeSpell { .. }
        | Operation::EmitPlayPermission { .. }
        | Operation::EmitProtection { .. }
        | Operation::EmitProhibition { .. }
        | Operation::EmitDamageRule { .. }
        | Operation::EmitRestriction { .. }
        | Operation::EmitGraveyardExile { .. }
        | Operation::ForEach { .. }
        | Operation::Simultaneous { .. }
        | Operation::ChooseOutsideCard { .. } => ReadKind::Refuse,
    }
}

/// Reject dry runs that inspect regions other than this chooser's own hand.
pub(super) fn safe_selection_read(
    engine: &MagicEngine,
    chooser: PlayerId,
    evaluation: &ProgramEvaluation,
    operation: &vizier_rules::Operation,
) -> bool {
    match classify(operation) {
        ReadKind::Pure => true,
        ReadKind::Query(kind) => vocabulary::query(kind),
        ReadKind::Action(kind) => vocabulary::action(kind),
        ReadKind::Decision(kind) => vocabulary::decision(kind),
        ReadKind::Region(kind, _) => vocabulary::region(kind),
        ReadKind::Matching(predicate, inputs, objects) => {
            if !inputs.is_empty() || !vocabulary::predicate(predicate) {
                return false;
            }
            let Some(Some(EvaluationValue::ObjectSet(cards))) = evaluation
                .continuation
                .registers
                .values
                .get(usize::from(objects.index))
            else {
                return false;
            };
            let hand = engine.location(ZoneKind::Hand, Some(chooser));
            cards.iter().all(|reference| match reference {
                crate::state::ObjectReference::Live(object) => engine
                    .state
                    .active_object(*object)
                    .is_some_and(|object| object.location == hand),
                crate::state::ObjectReference::LastKnown(_) => false,
            })
        }
        ReadKind::Selector(selector, inputs) => match vocabulary::selector(selector) {
            vocabulary::Selection::Boolean => inputs.is_empty(),
            vocabulary::Selection::Hand => {
                let [region] = inputs else {
                    return false;
                };
                evaluation
                    .continuation
                    .registers
                    .values
                    .get(usize::from(region.index))
                    == Some(&Some(EvaluationValue::Region(
                        engine.location(ZoneKind::Hand, Some(chooser)),
                    )))
            }
            vocabulary::Selection::Refuse => false,
        },
        ReadKind::Refuse => false,
    }
}

pub(super) fn safe_resolved_region(
    engine: &MagicEngine,
    chooser: PlayerId,
    evaluation: &ProgramEvaluation,
    operation: &vizier_rules::Operation,
) -> bool {
    match classify(operation) {
        ReadKind::Region(kind, out) => {
            vocabulary::region(kind)
                && evaluation
                    .continuation
                    .registers
                    .values
                    .get(usize::from(out.index))
                    == Some(&Some(EvaluationValue::Region(
                        engine.location(ZoneKind::Hand, Some(chooser)),
                    )))
        }
        ReadKind::Pure => true,
        ReadKind::Query(kind) => vocabulary::query(kind),
        ReadKind::Action(kind) => vocabulary::action(kind),
        ReadKind::Decision(kind) => vocabulary::decision(kind),
        ReadKind::Matching(predicate, _, _) => vocabulary::predicate(predicate),
        ReadKind::Selector(selector, _) => match vocabulary::selector(selector) {
            vocabulary::Selection::Hand | vocabulary::Selection::Boolean => true,
            vocabulary::Selection::Refuse => false,
        },
        ReadKind::Refuse => false,
    }
}
