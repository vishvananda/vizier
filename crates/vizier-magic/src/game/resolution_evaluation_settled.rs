//! Targets are tested once, as a resolution starts (CR 608.2b). A later
//! program or a later instruction of the cursor does not test them again: an
//! earlier one can move a target or give it hexproof. Only the slots that
//! were illegal at the start stay on the resolving object.

use super::context::Context;
use crate::game::evaluator::RuntimeQueries;
use crate::game::query::{AbilityTargetQueries, RulesQuery, TargetObservation};
use crate::state::StackChoices;
use vizier_content_magic::{AbilityDefId, TargetGroupDefinition};
use vizier_core::ObjectId;

/// What one program of a resolving invocation knows of the start.
#[derive(Clone, Copy)]
pub(in crate::game) struct SettledTargets<'a> {
    illegal: &'a [u32],
    /// The target groups of the invocation before those of this program.
    offset: u32,
}

impl SettledTargets<'_> {
    pub(in crate::game) fn was_illegal(
        &self,
        restriction: u32,
        occurrence: usize,
        index: usize,
    ) -> bool {
        slot(self.offset, restriction, occurrence, index)
            .is_none_or(|slot| self.illegal.contains(&slot))
    }
}

/// One target of the invocation: its group and its place in the group.
/// Expanded groups use player identities outside the catalog's u16 range.
/// They are the only groups of their invocation. Keep the identity for
/// legality checks, but pack the one-based position in the announced groups
/// (including empty groups) when recording or reading the result.
fn slot(offset: u32, restriction: u32, occurrence: usize, index: usize) -> Option<u32> {
    let local = if vizier_content_magic::opponent_target_groups::group_player(restriction).is_some()
    {
        u32::try_from(occurrence).ok()?.checked_add(1)?
    } else {
        restriction
    };
    let group = u16::try_from(offset.checked_add(local)?).ok()?;
    Some((u32::from(group) << 16) | u32::from(u16::try_from(index).ok()?))
}

/// The invocation chose a target, so the start of its resolution decides
/// which ones are legal.
fn tests_targets(context: &Context<'_>) -> bool {
    let choices = match context {
        Context::Spell { spell, .. } => &spell.choices,
        Context::Ability(ability) => &ability.choices,
        Context::Inherent { .. } => return false,
    };
    choices.targets().next().is_some()
}

/// The knowledge of the start for a program of the resolving `object` whose
/// target groups follow `offset` groups. A test before the resolution began
/// has none and reads the current state.
pub(super) fn settled<'a>(
    query: RulesQuery<'a>,
    object: ObjectId,
    context: &Context<'_>,
    offset: usize,
) -> Option<SettledTargets<'a>> {
    (tests_targets(context) && query.is_resolving_object(object)).then(|| SettledTargets {
        illegal: &query.active_flow().stack.illegal_slots,
        offset: u32::try_from(offset).unwrap_or(u32::MAX),
    })
}

/// The slots that are illegal as `object` begins to resolve.
pub(in crate::game) fn illegal_slots(query: RulesQuery<'_>, object: ObjectId) -> Vec<u32> {
    let Ok(context) = Context::load(query, object) else {
        return Vec::new();
    };
    let mut illegal = Vec::new();
    if !tests_targets(&context) {
        return illegal;
    }
    let Ok(source) = context.source(query, object) else {
        return illegal;
    };
    // A target can be described by what the activation cost paid.
    let query = match &context {
        Context::Ability(ability) => query.of_activation_paid_by(&ability.payment),
        Context::Spell { .. } | Context::Inherent { .. } => query,
    };
    let mut test = |ability: AbilityDefId,
                    groups: &[TargetGroupDefinition],
                    local: &StackChoices,
                    observation: TargetObservation,
                    offset: usize| {
        let queries = AbilityTargetQueries {
            observation,
            query,
            ability,
            groups,
            choices: local,
            source_controller: context.controller(),
            source: source.clone(),
            variables: Some(&local.variables),
            settled: None,
        };
        let Ok(offset) = u32::try_from(offset) else {
            return;
        };
        for (occurrence, group) in local.target_groups.iter().enumerate() {
            let spec = group.restriction.0;
            illegal.extend(
                group
                    .targets
                    .iter()
                    .enumerate()
                    .filter(|(_, target)| !queries.target_is_legal(spec, target))
                    .filter_map(|(index, _)| slot(offset, spec, occurrence, index)),
            );
        }
    };
    super::modal::for_each_program(query, &context, &mut test);
    super::splice::for_each_program(query, &context, &mut test);
    illegal
}
