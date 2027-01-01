//! Public source choices for a positive life gain, and for the order of the
//! rules that change a number of counters.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{AnalysisHandle, Context, SimulationError};
use crate::game::in_flight::{InFlightStage, RuleReplacementProposal};
use crate::{CommandOrigin, MagicEngine, ReplacementChoiceKind};
use vizier_core::PlayerId;

pub(in crate::game) const MAXIMUM_LIFE_GAIN_ANSWERS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingLifeGainReplacement {
    pub stack_object: AnalysisHandle,
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    /// Whether the order is that of count rules. Such a question has no gain.
    pub counted: bool,
    pub gain: i64,
    pub occurrence: u32,
    pub options: Vec<AnalysisHandle>,
    /// Source choices already made by this viewer in the same uncommitted plan.
    pub prior: Vec<AnalysisHandle>,
    /// Optional copy sources in offer order, then those already applied.
    pub token_copies: Vec<AnalysisHandle>,
    /// Option kinds followed by the prior nondeclined answer kinds. Needed
    /// when a chosen creature can itself also be a replacement source.
    pub token_kinds: Vec<ReplacementChoiceKind>,
    /// Zero-based indices of declines among prior answers.
    pub declines: Vec<u32>,
    /// An already selected object belongs to this chooser only.
    pub token_input: Option<AnalysisHandle>,
    pub populate_remaining: i64,
    pub token_remaining_work: Option<u64>,
    pub token_groups: Vec<(u32, Option<AnalysisHandle>)>,
    /// The permanents or cards of a payment that was chosen before the
    /// question, in the same uncommitted plan.
    pub paid: Vec<AnalysisHandle>,
}

impl SemanticPendingLifeGainReplacement {
    /// Declines consume an answer position without binding a hidden object.
    #[must_use]
    pub fn valid_token_order(&self) -> bool {
        let count = self.prior.len().saturating_add(self.declines.len());
        let request = self.token_input.is_some() || !self.token_groups.is_empty();
        let staged = request || self.token_remaining_work.is_some();
        count <= MAXIMUM_LIFE_GAIN_ANSWERS
            && (!staged || (self.counted && self.paid.is_empty()))
            && self
                .token_remaining_work
                .is_none_or(|work| !request && work > 0)
            && self.populate_remaining >= 0
            && (self.populate_remaining == 0 || self.token_input.is_some())
            && self
                .token_input
                .is_none_or(|input| input.0 != 0 && self.token_groups.is_empty())
            && self.token_groups.len() <= crate::MAX_ENUMERATED_OBJECT_CANDIDATES
            && self
                .token_groups
                .iter()
                .enumerate()
                .all(|(index, (group, target))| {
                    *group != 0
                        && target.is_none_or(|id| id.0 != 0)
                        && !self.token_groups[..index].iter().any(|(id, _)| id == group)
                })
            && self.token_copies.len() <= self.options.len().saturating_add(self.prior.len())
            && self.options.len() <= crate::MAX_ENUMERATED_OBJECT_CANDIDATES
            && (self.counted || (self.token_copies.is_empty() && self.declines.is_empty()))
            && self.options.len() >= if self.token_copies.is_empty() { 2 } else { 1 }
            && self.declines.windows(2).all(|pair| pair[0] < pair[1])
            && self
                .declines
                .last()
                .is_none_or(|last| usize::try_from(*last).is_ok_and(|index| index < count))
            && self.valid_copy_roles()
    }

    fn valid_copy_roles(&self) -> bool {
        use ReplacementChoiceKind::{MayCopyCreatureTokens, TokenCopyCreature};
        let handles = self.options.iter().chain(&self.prior);
        if self.token_kinds.is_empty() {
            return handles
                .filter(|handle| self.token_copies.contains(handle))
                .eq(self.token_copies.iter());
        }
        if !self.counted
            || self.token_copies.is_empty()
            || self.token_kinds.len() != self.options.len() + self.prior.len()
            || !self.token_kinds.contains(&MayCopyCreatureTokens)
            || !self.token_kinds.iter().all(|kind| kind.is_count())
            || !handles
                .zip(&self.token_kinds)
                .filter_map(|(handle, kind)| kind.optional_token_copy().then_some(handle))
                .eq(self.token_copies.iter())
        {
            return false;
        }
        let (options, prior) = self.token_kinds.split_at(self.options.len());
        let mut choosing_for = None;
        for (handle, &kind) in self.prior.iter().zip(prior) {
            if (kind == TokenCopyCreature) != choosing_for.is_some() || choosing_for == Some(handle)
            {
                return false;
            }
            choosing_for = (kind == MayCopyCreatureTokens).then_some(handle);
        }
        options
            .iter()
            .all(|&kind| (kind == TokenCopyCreature) == choosing_for.is_some())
            && choosing_for.is_none_or(|source| !self.options.contains(source))
    }

    /// Compare a visible or independently derived option with the role of
    /// this position. Ordinary attached copies use only their source list.
    pub(in crate::game) fn matches_copy_role(
        &self,
        index: usize,
        source: AnalysisHandle,
        kind: ReplacementChoiceKind,
    ) -> bool {
        if self.token_kinds.is_empty() {
            !matches!(
                kind,
                ReplacementChoiceKind::MayCopyCreatureTokens
                    | ReplacementChoiceKind::TokenCopyCreature
            ) && self.token_copies.contains(&source)
                == (kind == ReplacementChoiceKind::CopyAttachedTokens)
        } else {
            self.token_kinds.get(index) == Some(&kind)
        }
    }
}

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingLifeGainReplacement>, SimulationError> {
    use crate::game::life_replacement as life;
    let Some(cursor) = life::pending(engine) else {
        return Ok(None);
    };
    let InFlightStage::ReplacementChoice { proposal, options } = &cursor.stage else {
        return Ok(None);
    };
    let Some((player, amount, occurrence)) = asked(proposal) else {
        return Ok(None);
    };
    let counted = matches!(
        proposal,
        RuleReplacementProposal::CountedEvent { .. }
            | RuleReplacementProposal::TokenCreation { .. }
    );
    let Some(stack_object) = life::pending_stack_object(engine) else {
        return Ok(None);
    };
    if engine.decision_authority(player) != Some(context.view.viewer)
        || cursor.meta.origin != CommandOrigin::Player
        || engine.boundary_work.is_some()
        || cursor.rule_replacement_selections.len() > MAXIMUM_LIFE_GAIN_ANSWERS
        || options.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || engine.validate_in_flight().is_err()
    {
        return Ok(None);
    }
    let mut prior = Vec::new();
    let mut declines = Vec::new();
    for (index, answer) in cursor.rule_replacement_selections.iter().enumerate() {
        let Some((player, _, _)) = asked(&answer.proposal) else {
            return Ok(None);
        };
        if engine.decision_authority(player) != Some(context.view.viewer) {
            return Ok(None);
        }
        if let Some(source) = answer.selected.and_then(|selected| selected.source) {
            prior.push(context.bound_object(source)?);
        } else if answer.selected.is_none()
            && matches!(
                answer.proposal,
                RuleReplacementProposal::TokenCreation { .. }
            )
        {
            declines.push(u32::try_from(index).map_err(|_| SimulationError::InvalidObservation)?);
        } else {
            return Ok(None);
        }
    }
    let mut token_input = None;
    let mut token_groups = Vec::new();
    let mut populate_remaining = 0;
    let mut token_remaining_work = None;
    if let RuleReplacementProposal::TokenCreation { input, groups, .. } = proposal {
        if let Some(evaluation) = &cursor.evaluation
            && input.is_none()
            && groups.is_empty()
        {
            let work = evaluation.continuation.state.remaining_work;
            let fresh = crate::game::resolution_evaluation::token_order::rebuild(
                engine,
                stack_object,
                player,
                0,
                false,
                false,
                Some(work),
            )
            .map_err(|_| SimulationError::IncompleteKnowledge)?;
            if !crate::game::resolution_evaluation::same_read(engine, &fresh, evaluation) {
                return Err(SimulationError::IncompleteKnowledge);
            }
            token_remaining_work = Some(work);
        }
        token_input = input.map(|id| context.bound_object(id)).transpose()?;
        for (group, target) in groups {
            token_groups.push((
                *group,
                target.map(|id| context.bound_object(id)).transpose()?,
            ));
        }
        if let Some(crate::state::EvaluationRequest::Populate(request)) = cursor
            .evaluation
            .as_ref()
            .and_then(|evaluation| evaluation.requests.front())
        {
            populate_remaining = request.remaining;
        }
    }
    let mut token_kinds = Vec::new();
    let mut token_copies = options
        .iter()
        .filter(|option| option.kind.optional_token_copy())
        .map(|option| {
            context.bound_object(option.source.ok_or(SimulationError::InvalidObservation)?)
        })
        .collect::<Result<Vec<_>, _>>()?;
    if matches!(proposal, RuleReplacementProposal::TokenCreation { .. }) {
        let chosen = cursor
            .rule_replacement_selections
            .iter()
            .filter_map(|answer| answer.selected);
        let kinds = options
            .iter()
            .map(|option| option.kind)
            .chain(chosen.clone().map(|option| option.kind));
        if kinds
            .clone()
            .any(|kind| kind == ReplacementChoiceKind::MayCopyCreatureTokens)
        {
            token_kinds.extend(kinds);
        }
        for selected in chosen {
            if selected.kind.optional_token_copy() {
                token_copies.push(
                    context.bound_object(
                        selected.source.ok_or(SimulationError::InvalidObservation)?,
                    )?,
                );
            }
        }
    }
    let options = options
        .iter()
        .map(|option| {
            context.bound_object(option.source.ok_or(SimulationError::InvalidObservation)?)
        })
        .collect::<Result<_, _>>()?;
    let paid = life::paid(engine)
        .into_iter()
        .flat_map(|selection| selection.objects)
        .map(|object| context.bound_object(object))
        .collect::<Result<_, _>>()?;
    Ok(Some(SemanticPendingLifeGainReplacement {
        stack_object: context.bound_object(stack_object)?,
        command_player: cursor.meta.player,
        decision_player: player,
        counted,
        gain: amount,
        occurrence,
        options,
        prior,
        token_copies,
        token_kinds,
        declines,
        token_input,
        populate_remaining,
        token_remaining_work,
        token_groups,
        paid,
    }))
}

/// The player, the life and the occurrence that one question of this family
/// states.
pub(in crate::game) const fn asked(
    proposal: &RuleReplacementProposal,
) -> Option<(PlayerId, i64, u32)> {
    match proposal {
        RuleReplacementProposal::LifeGain {
            player,
            amount,
            occurrence,
        } => Some((*player, *amount, *occurrence)),
        RuleReplacementProposal::TokenCreation {
            player, occurrence, ..
        }
        | RuleReplacementProposal::CountedEvent { player, occurrence } => {
            Some((*player, 0, *occurrence))
        }
        RuleReplacementProposal::Destruction { .. }
        | RuleReplacementProposal::DeathZoneMove { .. }
        | RuleReplacementProposal::Draw { .. }
        | RuleReplacementProposal::Turn { .. } => None,
    }
}
