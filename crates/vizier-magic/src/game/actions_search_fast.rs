//! Search-mode one-shot execution for simple hand spells and battlefield
//! activated abilities, avoiding intermediate in-flight suspension and
//! re-projection when a complete decision is already planned.

use vizier_core::ObjectId;

use super::command::rejected;
use super::in_flight::{InFlightSubject, UnhashedFences};
use super::{
    AbilityActivation, CommandRejection, ExecutionMode, MagicCommandMeta, MagicEngine,
    MagicOutcome, ManaAbilityActivation,
};
use crate::state::{
    ExecutionState, GameInstanceStatus, MatchStatus, StackChoices, TargetGroup, TargetOccurrenceId,
    TargetRef, TargetSpecId,
};

impl MagicEngine {
    /// Executes a simple hand spell cast together with its optional single
    /// target and pure mana source payment in a single search-mode command,
    /// returning `None` when any precondition requires the full multi-step
    /// announcement flow.
    pub(in crate::game) fn try_submit_search_simple_cast(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        target: Option<TargetRef>,
        sources: &[ManaAbilityActivation],
    ) -> Option<MagicOutcome> {
        if self.execution_mode != ExecutionMode::Search
            || !self.idempotency.is_empty()
            || self.in_flight.is_some()
            || self.boundary_work.is_some()
            || self.work_budget == 0
            || matches!(self.state.status, MatchStatus::Ended { .. })
            || matches!(self.active_game().status, GameInstanceStatus::Complete { .. })
            || !matches!(self.active_game().execution, ExecutionState::Ready)
            || super::resolution_evaluation::voting::hidden_tally_due(self)
            || self.validate_meta(meta).is_err()
            || self.priority_holder() != Some(meta.player)
            || !self.player(meta.player).is_some_and(|p| p.mana.is_empty())
        {
            return None;
        }
        let _span = crate::state::profile::span("submit_once");
        let subject = InFlightSubject::Cast(object);
        let info = self.plain_hand_spell_info(Some(meta.player), object)?;
        if !info.has_fixed_mana_cost
            || info.has_spell_targets != target.is_some()
            || self.pack.is_land(info.card)
            || !self
                .pack
                .get(info.card)
                .is_some_and(|card| card.casting_restrictions.is_empty())
            || self.original_expansion_action_allowed(info.card) != Ok(true)
            || super::cast_method::controller(self, object, meta.player) != meta.player
            || !super::spell_casting_prohibition::allowed(self.rules_query())
            || !super::spell_casting_prohibition::within_spell_limit(self, meta.player)
            || super::offered_cost::declined(self, object)
            || super::controlled_play::is_instructed_cast(self, subject)
            || super::delayed_free_cast::cast_context(self, object, meta.player).is_some()
            || super::cascade::cast_context(self, object, meta.player).is_some()
            || super::resolution_evaluation::draw_cast::cast_context(self, object, meta.player)
                .is_some()
            || !self.rules_query().has_static_free_battlefield()
        {
            return None;
        }
        let empty = StackChoices::default();
        if !self.pack.can_cast_at_instant_speed(info.card) && !self.sorcery_timing(meta.player) {
            return None;
        }
        if self.pack.has_phyrexian_costs
            && self
                .phyrexian_life_only_options(subject, &empty)
                .is_some_and(|opts| !opts.is_empty())
        {
            return None;
        }
        let mut choices = StackChoices::default();
        if let Some(target_ref) = target {
            let fast_group = info
                .spell_ability
                .and_then(|id| self.pack.catalog().ability(id))
                .filter(|_| self.target_division_total(subject, &empty).is_none())
                .and_then(|ability| {
                    self.rules_query().try_fast_single_target_legal(
                        ability,
                        meta.player,
                        &crate::state::ObjectReference::Live(object),
                        &target_ref,
                    )
                });
            let group_id = match fast_group {
                Some(Ok(id)) => {
                    if crate::state::verifying_memos() {
                        let raw_target = match target_ref {
                            TargetRef::Player(player) => crate::Target::Player(player),
                            TargetRef::Object(obj) => crate::Target::Object(obj),
                            TargetRef::Team(_) => return None,
                        };
                        let groups =
                            self.legal_target_groups_for_subject_with_choices(subject, &empty);
                        assert!(
                            matches!(groups.as_slice(), [g] if g.id == id && g.legal_targets.contains(&raw_target)),
                            "fast single target legality disagreed with full scan"
                        );
                    }
                    id
                }
                Some(Err(())) => return None,
                None => {
                    let raw_target = match target_ref {
                        TargetRef::Player(player) => crate::Target::Player(player),
                        TargetRef::Object(obj) => crate::Target::Object(obj),
                        TargetRef::Team(_) => return None,
                    };
                    let groups =
                        self.legal_target_groups_for_subject_with_choices(subject, &empty);
                    let [group] = groups.as_slice() else {
                        return None;
                    };
                    if group.minimum != 1
                        || group.maximum != 1
                        || group.ordered
                        || group.allow_repeated
                        || !group.candidate_partitions.is_empty()
                        || !group.relations.is_empty()
                        || self.target_division_total(subject, &empty).is_some()
                        || !group.legal_targets.contains(&raw_target)
                    {
                        return None;
                    }
                    group.id
                }
            };
            choices.target_groups.push(TargetGroup {
                occurrence: TargetOccurrenceId(u64::from(group_id)),
                restriction: TargetSpecId(group_id),
                targets: vec![target_ref],
            });
        }
        let _fences = UnhashedFences::enter();
        Some(self.finish_cast_with_payment(
            meta,
            subject,
            &choices,
            sources,
            super::phyrexian_payment::LifePayment::ManaFirst,
            None,
        ))
    }

    /// Executes a simple battlefield activated ability together with its
    /// optional single target and optional mana sources in a single
    /// search-mode command, returning `None` when the full multi-step
    /// announcement flow is required.
    pub(in crate::game) fn try_submit_search_simple_activation(
        &mut self,
        meta: MagicCommandMeta,
        activation: AbilityActivation,
        target: Option<TargetRef>,
        sources: &[ManaAbilityActivation],
    ) -> Option<MagicOutcome> {
        if self.execution_mode != ExecutionMode::Search
            || !self.idempotency.is_empty()
            || self.in_flight.is_some()
            || self.boundary_work.is_some()
            || self.work_budget == 0
            || matches!(self.state.status, MatchStatus::Ended { .. })
            || matches!(self.active_game().status, GameInstanceStatus::Complete { .. })
            || !matches!(self.active_game().execution, ExecutionState::Ready)
            || super::resolution_evaluation::voting::hidden_tally_due(self)
            || self.validate_meta(meta).is_err()
            || self.priority_holder() != Some(meta.player)
            || !self.player(meta.player).is_some_and(|p| p.mana.is_empty())
            || !self.may_have_activation(activation.source)
        {
            return None;
        }
        let _span = crate::state::profile::span("submit_once");
        let ability = self
            .effective_activated_ability_definition(activation.source, activation.ability_ordinal)?
            .clone();
        if super::web_slinging::ability(self, activation.source)
            .is_some_and(|cost| cost.id == ability.id)
            || super::surge::ability(self, activation.source)
                .is_some_and(|surge| surge.id == ability.id)
            || super::emerge::ability(self, activation.source)
                .is_some_and(|emerge| emerge.id == ability.id)
            || ability.activation.as_ref().is_none_or(|def| {
                def.is_mana_ability && !super::activation::mana_ability_needs_activation(&ability)
            })
            || !self.activation_source_can_pay(meta.player, activation, &ability)
        {
            return None;
        }
        let subject = InFlightSubject::ActivatedAbility(activation);
        if self.announcement_choices(meta.player, activation).offered.is_some()
            || ability.announcement_mode_choice().is_some()
            || self.subject_has_variable_cost(subject)
            || super::random_targets::drawn(self, subject)
            || self.subject_requires_cost_choice(subject)
        {
            return None;
        }
        let empty = StackChoices::default();
        if self.pack.has_phyrexian_costs
            && self
                .phyrexian_life_payment_plan(meta.player, activation, &empty, &[], &[], &[])
                .is_some()
        {
            return None;
        }
        let mut choices = StackChoices::default();
        let static_free = self.rules_query().has_static_free_battlefield();
        if let Some(target_ref) = target {
            let fast_group = (static_free && self.target_division_total(subject, &empty).is_none())
                .then(|| {
                    self.rules_query().try_fast_single_target_legal(
                        &ability,
                        meta.player,
                        &crate::state::ObjectReference::Live(activation.source),
                        &target_ref,
                    )
                })
                .flatten();
            match fast_group {
                Some(Ok(group_id)) => {
                    choices.target_groups.push(TargetGroup {
                        occurrence: TargetOccurrenceId(u64::from(group_id)),
                        restriction: TargetSpecId(group_id),
                        targets: vec![target_ref],
                    });
                }
                Some(Err(())) => return None,
                None => {
                    let groups = self.legal_target_groups_for_subject(subject);
                    let raw_target = match target_ref {
                        TargetRef::Player(player) => crate::Target::Player(player),
                        TargetRef::Object(obj) => crate::Target::Object(obj),
                        TargetRef::Team(_) => return None,
                    };
                    let [group] = groups.as_slice() else {
                        return None;
                    };
                    if group.minimum != 1
                        || group.maximum != 1
                        || group.ordered
                        || group.allow_repeated
                        || !group.candidate_partitions.is_empty()
                        || !group.relations.is_empty()
                        || self.target_division_total(subject, &empty).is_some()
                        || !group.legal_targets.contains(&raw_target)
                    {
                        return None;
                    }
                    choices.target_groups.push(TargetGroup {
                        occurrence: TargetOccurrenceId(u64::from(group.id)),
                        restriction: TargetSpecId(group.id),
                        targets: vec![target_ref],
                    });
                    if !static_free
                        && self.flagbearer_target_selection_is_legal(
                            subject,
                            meta.player,
                            meta.player,
                            std::slice::from_ref(group),
                            &choices,
                        ) != Ok(true)
                    {
                        return None;
                    }
                }
            }
        } else if !ability.targets.is_empty() && !self.legal_target_groups_for_subject(subject).is_empty() {
            return None;
        }
        if self
            .validate_in_flight_choices(subject, meta.player, &choices)
            .is_err()
        {
            return Some(rejected(CommandRejection::CannotPay));
        }
        if !self.additional_costs_have_completion(meta.player, subject, &choices) {
            return Some(rejected(CommandRejection::CannotPay));
        }
        let _fences = UnhashedFences::enter();
        Some(self.finish_activation_with_sources(meta, activation, &choices, sources, None, false))
    }
}
