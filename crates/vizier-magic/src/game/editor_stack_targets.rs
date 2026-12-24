//! Rebind announced target slots without changing any other announcement fact.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::BTreeSet;
use vizier_core::ObjectId;

use super::{PositionDraft, PositionEdit, PositionEditError, SemanticSetup};
use crate::game::in_flight::InFlightSubject;
use crate::state::{
    MagicEventKind, ObjectRole, StackChoices, TargetOccurrenceId, TargetRef, ZoneKind,
};
use crate::{MagicEngine, PendingTargetGroup, Target, TargetSelection};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorTargetReplacement {
    pub occurrence: TargetOccurrenceId,
    pub targets: Vec<Target>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorStackTargetGroup {
    pub occurrence: TargetOccurrenceId,
    /// Original slot order. Keeping a target does not require it to remain legal.
    pub current: Vec<Target>,
    /// New targets must be legal; dependent groups reflect the proposed choices.
    pub candidates: Vec<Target>,
    pub allow_repeated: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorStackTargetOptions {
    pub groups: Vec<EditorStackTargetGroup>,
    pub validation_error: Option<PositionEditError>,
}

impl PositionDraft {
    /// Discover replacements using the same target domain as normal decisions.
    /// None starts from the exact current announcement. A supplied proposal must
    /// retain every occurrence and slot; query validation never changes the draft.
    ///
    /// # Errors
    /// Refuses stale revisions, missing stack objects and unsupported target shapes.
    pub fn discover_stack_targets(
        &self,
        revision: u64,
        object: ObjectId,
        proposal: Option<&[EditorTargetReplacement]>,
    ) -> Result<EditorStackTargetOptions, PositionEditError> {
        if revision != self.revision() {
            return Err(PositionEditError::StaleRevision);
        }
        let setup = SemanticSetup::new(self.engine().clone())
            .map_err(|_| PositionEditError::UnsafeBoundary)?;
        super::stack::boundary(&setup)?;
        let engine = setup.engine();
        let (subject, original) = context(engine, object)?;
        let values = proposal.map_or_else(|| replacements(original), |value| Ok(value.to_vec()))?;
        let candidate = substitute(original, &values)?;
        let groups = offers(engine, object, subject, &candidate)?;
        let options = original
            .target_groups
            .iter()
            .zip(&groups)
            .map(|(current, offered)| {
                Ok(EditorStackTargetGroup {
                    occurrence: current.occurrence,
                    current: current
                        .targets
                        .iter()
                        .map(endpoint)
                        .collect::<Result<_, _>>()?,
                    candidates: offered.legal_targets.clone(),
                    allow_repeated: offered.allow_repeated,
                })
            })
            .collect::<Result<_, PositionEditError>>()?;
        let validation_error = self
            .clone()
            .apply(
                revision,
                &[PositionEdit::RetargetStack {
                    object,
                    groups: values,
                }],
            )
            .err();
        Ok(EditorStackTargetOptions {
            groups: options,
            validation_error,
        })
    }
}

pub(super) fn apply(
    setup: &mut SemanticSetup,
    object: ObjectId,
    groups: &[EditorTargetReplacement],
) -> Result<(), PositionEditError> {
    super::stack::boundary(setup)?;
    let engine = setup.engine();
    let (subject, before) = context(engine, object)?;
    let after = substitute(before, groups)?;
    if after == *before {
        return Ok(());
    }
    let offered = offers(engine, object, subject, &after)?;
    validate(before, &after, &offered)?;
    let event = MagicEventKind::StackChoicesChanged {
        object,
        before: Box::new(before.clone()),
        after: Box::new(after),
    };
    setup
        .stage(vec![event])
        .map_err(|_| PositionEditError::InvalidPosition)?;
    super::stack::reopen_priority(setup)
}

fn context(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<(InFlightSubject, &StackChoices), PositionEditError> {
    let entry = engine
        .state
        .active_object(object)
        .ok_or(PositionEditError::MissingObject)?;
    if entry.location != engine.location(ZoneKind::Stack, None) {
        return Err(PositionEditError::InvalidStack);
    }
    match &entry.role {
        ObjectRole::Spell(spell) => Ok((InFlightSubject::Cast(object), &spell.choices)),
        ObjectRole::StackAbility(ability) => {
            Ok((InFlightSubject::ResolutionAbility(object), &ability.choices))
        }
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => Err(PositionEditError::UnsupportedStackTargets),
    }
}

fn endpoint(value: &TargetRef) -> Result<Target, PositionEditError> {
    match value {
        TargetRef::Object(id) => Ok(Target::Object(*id)),
        TargetRef::Player(id) => Ok(Target::Player(*id)),
        TargetRef::Team(_) => Err(PositionEditError::UnsupportedStackTargets),
    }
}
fn replacements(choices: &StackChoices) -> Result<Vec<EditorTargetReplacement>, PositionEditError> {
    choices
        .target_groups
        .iter()
        .map(|group| {
            Ok(EditorTargetReplacement {
                occurrence: group.occurrence,
                targets: group
                    .targets
                    .iter()
                    .map(endpoint)
                    .collect::<Result<_, _>>()?,
            })
        })
        .collect()
}
fn substitute(
    before: &StackChoices,
    values: &[EditorTargetReplacement],
) -> Result<StackChoices, PositionEditError> {
    if values.len() > 64 || values.iter().any(|group| group.targets.len() > 256) {
        return Err(PositionEditError::Bounds);
    }
    if values.len() != before.target_groups.len()
        || values
            .iter()
            .map(|group| group.occurrence)
            .collect::<BTreeSet<_>>()
            .len()
            != values.len()
    {
        return Err(PositionEditError::InvalidStackTargets);
    }
    let mut after = before.clone();
    for original in &mut after.target_groups {
        let selected = values
            .iter()
            .find(|group| group.occurrence == original.occurrence)
            .ok_or(PositionEditError::InvalidStackTargets)?;
        if selected.targets.len() != original.targets.len() {
            return Err(PositionEditError::InvalidStackTargets);
        }
        original.targets = selected
            .targets
            .iter()
            .copied()
            .map(crate::game::resolve_targets::target_ref)
            .collect();
    }
    Ok(after)
}
fn offers(
    engine: &MagicEngine,
    object: ObjectId,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> Result<Vec<PendingTargetGroup>, PositionEditError> {
    let groups = engine.legal_target_groups_for_subject_with_choices(subject, choices);
    if groups.len() != choices.target_groups.len()
        || groups
            .iter()
            .map(|group| group.id)
            .collect::<BTreeSet<_>>()
            .len()
            != groups.len()
        || choices
            .target_groups
            .iter()
            .map(|group| group.restriction)
            .collect::<BTreeSet<_>>()
            .len()
            != choices.target_groups.len()
    {
        return Err(PositionEditError::UnsupportedStackTargets);
    }
    choices
        .target_groups
        .iter()
        .map(|original| {
            let mut offered = groups
                .iter()
                .find(|group| group.id == original.restriction.0)
                .ok_or(PositionEditError::UnsupportedStackTargets)?
                .clone();
            offered
                .legal_targets
                .retain(|target| *target != Target::Object(object));
            let count =
                u32::try_from(original.targets.len()).map_err(|_| PositionEditError::Bounds)?;
            offered.minimum = count;
            offered.maximum = count;
            Ok(offered)
        })
        .collect()
}
fn validate(
    before: &StackChoices,
    after: &StackChoices,
    offered: &[PendingTargetGroup],
) -> Result<(), PositionEditError> {
    let mut expected = offered.to_vec();
    let mut actual = Vec::new();
    for ((original, selected), group) in before
        .target_groups
        .iter()
        .zip(&after.target_groups)
        .zip(&mut expected)
    {
        let mut targets = Vec::new();
        for (old, new) in original.targets.iter().zip(&selected.targets) {
            let target = endpoint(new)?;
            if new == old {
                // Retention is per slot: another old illegal target is not a legal replacement.
                if !group.legal_targets.contains(&target) {
                    group.legal_targets.push(target);
                }
            } else if !offered
                .iter()
                .find(|offered| offered.id == group.id)
                .is_some_and(|offered| offered.legal_targets.contains(&target))
            {
                return Err(PositionEditError::InvalidStackTargets);
            }
            targets.push(target);
        }
        actual.push(TargetSelection {
            group_id: group.id,
            targets,
            divisions: Vec::new(),
        });
    }
    crate::game::target_selection::validate(&expected, &actual)
        .ok_or(PositionEditError::InvalidStackTargets)?;
    Ok(())
}
