//! Atomic events within resolution, followed by a revision-fenced decision.

use super::{
    BoundaryPlan, BoundaryTransactionPlan, MagicCommandMeta, MagicEngine, MagicOutcome, PlayerId,
    RulesSource, boundary_work, faulted, initial_mutations,
};
use crate::game::in_flight::{
    DiscardPlacementSelection, InFlightAction, InFlightStage, InFlightSubject,
    ObjectGroupSelection, RuleReplacementSelection,
};

/// Answers to the same suspended request, transferred across a committed boundary.
#[derive(Default)]
pub(in crate::game) struct ResolutionAnswers {
    object_groups: Vec<ObjectGroupSelection>,
    discard_placements: Vec<DiscardPlacementSelection>,
    rule_replacements: Vec<RuleReplacementSelection>,
}

impl ResolutionAnswers {
    pub(in crate::game) fn from_cursor(cursor: &InFlightAction) -> Self {
        Self {
            object_groups: cursor.object_group_selections.clone(),
            discard_placements: cursor.discard_placement_selections.clone(),
            rule_replacements: cursor.rule_replacement_selections.clone(),
        }
    }
}

pub(in crate::game) struct ResolutionDecision {
    pub subject: InFlightSubject,
    pub player: PlayerId,
    pub stage: InFlightStage,
    pub mana_abilities: Vec<crate::ManaAbilityActivation>,
    pub special_mana: Vec<crate::state::EffectId>,
    pub evaluation: Option<crate::state::ProgramEvaluation>,
    pub answers: ResolutionAnswers,
}

impl ResolutionDecision {
    pub(in crate::game) fn into_cursor(
        self,
        state: &crate::state::MagicState,
        meta: MagicCommandMeta,
    ) -> Result<crate::game::in_flight::InFlightAction, crate::EngineFault> {
        let mut cursor = crate::game::in_flight::InFlightAction::after_boundary(
            state,
            meta,
            self.subject,
            self.player,
            self.stage,
        )?;
        cursor.activated_mana_abilities = self.mana_abilities;
        cursor.activated_special_mana = self.special_mana;
        cursor.evaluation = self.evaluation;
        cursor.object_group_selections = self.answers.object_groups;
        cursor.discard_placement_selections = self.answers.discard_placements;
        cursor.rule_replacement_selections = self.answers.rule_replacements;
        cursor.refresh_hash();
        Ok(cursor)
    }
}

/// Zone changes can retire objects retained by a spell's frozen payment set.
/// Bind those exact incarnations after staging, before state and cursor commit.
pub(in crate::game) fn retain_payment_objects(
    query: crate::game::query::RulesQuery<'_>,
    decision: &mut ResolutionDecision,
) -> Result<Option<crate::state::MagicEventKind>, crate::EngineFault> {
    let InFlightStage::Payment(choices) = &mut decision.stage else {
        return Ok(None);
    };
    if matches!(
        decision.subject,
        InFlightSubject::ResolutionAbility(_) | InFlightSubject::ResolutionSpell(_)
    ) && crate::game::combat_target_payment::retains_ordered_payment_objects(choices)
    {
        for reference in &mut choices.ordered_objects {
            query
                .resume_information_reference(reference)
                .ok_or(crate::EngineFault::InvalidInFlightChoices)?;
        }
        return Ok(None);
    }
    let InFlightSubject::ResolutionSpell(object) = decision.subject else {
        return Ok(None);
    };
    let spell = query
        .stack_spell(object)
        .ok_or(crate::EngineFault::StackObject)?;
    let before = spell.choices.clone();
    let originally_matched = *choices == before;
    let mut retained = choices.clone();
    for reference in &mut retained.ordered_objects {
        if query.resume_information_reference(reference).is_none() {
            return if originally_matched {
                Err(crate::EngineFault::InvalidInFlightChoices)
            } else {
                Ok(None)
            };
        }
    }
    // The zone reducer may already have rebound the spell's information.
    // Normalize the candidate cursor before comparing those exact choices;
    // unrelated resolution selections still receive no retention grant.
    if !originally_matched && retained != before {
        return Ok(None);
    }
    *choices = retained;
    Ok(
        (*choices != before).then(|| crate::state::MagicEventKind::StackChoicesChanged {
            object,
            before,
            after: Box::new(choices.clone()),
        }),
    )
}

impl MagicEngine {
    pub(in crate::game) fn commit_resolution_pause(
        &mut self,
        meta: MagicCommandMeta,
        source: RulesSource,
        plan: BoundaryPlan,
        decision: ResolutionDecision,
    ) -> MagicOutcome {
        let plan = if crate::game::mana_damage::has_damage(self, &plan) {
            match crate::game::mana_damage::prepare(self, meta, &source, plan) {
                Ok(crate::game::mana_damage::Plan::Complete(plan)) => *plan,
                Ok(crate::game::mana_damage::Plan::Choice(choice, progress)) => {
                    return crate::game::mana_damage::suspend(self, meta, &choice, progress);
                }
                Err(error) => return faulted(error),
            }
        } else {
            plan
        };
        self.commit_resolution_pause_initial(meta, source, initial_mutations(plan), decision)
    }

    pub(in crate::game) fn commit_resolution_pause_initial(
        &mut self,
        meta: MagicCommandMeta,
        source: RulesSource,
        initial: super::InitialPlan,
        decision: ResolutionDecision,
    ) -> MagicOutcome {
        self.invalidate_changed_commit_hash();
        let base_revision = self.state.revision;
        let result = boundary_work::run_resolution_pause_transaction(
            &mut self.state,
            crate::game::query_environment::RulesEnvironment::new(
                &self.pack,
                &self.characteristic_rules,
                self.cost_query_regions.as_deref(),
            ),
            BoundaryTransactionPlan {
                meta,
                source,
                initial_prefixes: Vec::new(),
                initial,
                priority_holder: None,
                work_budget: self.work_budget,
                execution_mode: self.execution_mode,
            },
            decision,
        );
        let (events, continuation) = match result {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
        self.in_flight = Some(continuation);
        self.accept_events(meta, base_revision, events)
    }
}
