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
    /// The static-free casting fast paths can skip stack restrictions only
    /// when every spell is a plain, face-up spell. For example, split second
    /// on a different spell changes which cards can be cast (CR 702.61a).
    #[inline]
    pub(super) fn stack_all_plain_hand_spells(&self) -> bool {
        use crate::state::ObjectRole;
        self.stack_objects().iter().all(|&obj| {
            self.state.objects().get(obj).is_some_and(|st| {
                matches!(
                    st.role,
                    ObjectRole::StackAbility(_) | ObjectRole::InherentAbility(_)
                ) || st.representation.card_like().is_some_and(|card| {
                    card.copy.is_none()
                        && card.face.face_down.is_none()
                        && self
                            .pack
                            .face_spell_info(card.face.face)
                            .is_some_and(|info| info.is_plain_hand_spell)
                })
            })
        })
    }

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
            || matches!(
                self.active_game().status,
                GameInstanceStatus::Complete { .. }
            )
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
            || !self.stack_all_plain_hand_spells()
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
                    let groups = self.legal_target_groups_for_subject_with_choices(subject, &empty);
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
        if let Some(outcome) =
            self.try_commit_fast_plain_hand_cast(meta, object, info, choices.clone(), sources)
        {
            return Some(outcome);
        }
        Some(self.finish_cast_with_payment(
            meta,
            subject,
            &choices,
            sources,
            super::phyrexian_payment::LifePayment::ManaFirst,
            None,
        ))
    }

    /// Direct fast cast builder for plain fixed-cost hand spells paid purely
    /// with untapped `SimpleTapMana` permanents on a settled static-free board.
    /// Bypasses `finish_cast_with_payment`'s multi-helper planning pipeline and
    /// commits directly through `try_commit_settled_boundary_plan`.
    fn try_commit_fast_plain_hand_cast(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        info: crate::cardpack::runtime_index::FaceSpellInfo,
        mut choices: StackChoices,
        sources: &[ManaAbilityActivation],
    ) -> Option<MagicOutcome> {
        use crate::state::{
            CardSubstrate, ComponentArrangement, LockedCost, MagicCost as _, MagicEventKind,
            ObjectReference, ObjectRole, RegionPlacement, RulesSource, SpellState,
            ZoneChangeRequest, ZoneKind,
        };
        if sources.is_empty()
            || info.is_split
            || info.has_adventure
            || info.has_bestow
            || info.has_self_cost_modifier
            || info.has_affinity_or_undaunted
            || info.has_counted_additional_cost
            || !self
                .objects_in(self.location(ZoneKind::Command, None))
                .is_empty()
        {
            return None;
        }
        let card_obj = self.state.objects().get(object)?;
        let old_location = card_obj.location;
        if old_location != self.location(ZoneKind::Hand, Some(meta.player))
            || !card_obj.counters.is_empty()
            || !card_obj.designations.is_empty()
        {
            return None;
        }
        let card_like = card_obj.representation.card_like()?;
        if card_like.copy.is_some()
            || card_like.face.face_down.is_some()
            || card_like.face.cast_method.is_some()
        {
            return None;
        }
        let CardSubstrate::Components {
            definition,
            arrangement: ComponentArrangement::Single { .. },
            ..
        } = &card_like.substrate
        else {
            return None;
        };
        if *definition != info.card
            || self.pack.default_face(*definition).map(|f| f.id) != Some(card_like.face.face)
        {
            return None;
        }
        let face = self.pack.catalog().face(card_like.face.face)?;
        if let Some(spell_ab_id) = info.spell_ability {
            let spell_ab = self.pack.catalog().ability(spell_ab_id)?;
            if !spell_ab.additional_costs.is_empty()
                || spell_ab.target_count_cost_increase.is_some()
            {
                return None;
            }
        }
        if face.abilities.iter().any(|id| {
            self.pack
                .catalog()
                .ability(*id)
                .is_none_or(|ab| self.pack.ability_held_condition(ab).is_some())
        }) {
            return None;
        }
        let options = self
            .pack
            .locked_card_cost_payment_options(*definition, &choices.variables)?;
        let [option] = options.as_slice() else {
            return None;
        };
        if option.life != 0 || option.phyrexian != 0 || option.requirements.is_empty() {
            return None;
        }
        let requirements = option.requirements.clone();
        let (mut mutations, payable) = self.plan_fast_simple_tap_mana(meta.player, sources)?;
        let subject = InFlightSubject::Cast(object);
        let spend_kind = self.mana_spend_kind_as_elected(subject, &choices);
        let payment = super::mana::spend_mana_with_assignments(
            &payable,
            &requirements,
            &spend_kind,
            &super::mana::ManaSpendPermissions::default(),
            self.unlimited_mana_for(meta.player),
            &[],
        )?;
        let spell_program = self.spell_program_for_cast_subject(subject, &choices);
        choices.set_main_phase_caster(super::addendum::capture(self, meta.player, spell_program));
        choices.cast_outside_sorcery_timing =
            super::flash_cleanup::capture(self, card_like.face.face, meta.player);
        let locked_cost = LockedCost::spell(requirements, 0);
        let next_event = self.state.next_event;
        let spell = SpellState {
            controller: meta.player,
            cast_from: old_location,
            cast_via: crate::state::CastMethod::Normal,
            program: spell_program,
            choices: choices.clone(),
            cost: locked_cost,
            payment: payment.record,
            cast_event: next_event,
        };
        let game = self.state.active_game_id();
        let spell_request = ZoneChangeRequest::move_to(
            object,
            game,
            self.location(ZoneKind::Stack, None),
            RegionPlacement::Top,
            ObjectRole::Spell(vizier_core::Shared::new(spell)),
        )
        .with_face_down(None)
        .with_completed_cast();
        mutations.push(MagicEventKind::ManaChanged {
            game,
            player: meta.player,
            before: Vec::new(),
            after: payment.remaining,
        });
        let mut plan = super::command::BoundaryPlan {
            before: mutations,
            zone_change_batches: vec![vec![spell_request]],
            after: vec![self.reset_priority_mutation(meta.player)],
            ..super::command::BoundaryPlan::default()
        };
        let mut reference_engine = crate::state::verifying_memos().then(|| self.clone());
        let outcome = self.try_commit_settled_boundary_plan(
            meta,
            &RulesSource::Object(ObjectReference::Live(object)),
            &mut plan,
            None,
        )?;
        if let Some(ref mut expected) = reference_engine {
            let _ = expected.finish_cast_with_payment(
                meta,
                subject,
                &choices,
                sources,
                super::phyrexian_payment::LifePayment::ManaFirst,
                None,
            );
            assert_eq!(
                self.state.canonical_hash(),
                expected.state.canonical_hash(),
                "fast plain hand cast disagreed with finish_cast_with_payment"
            );
        }
        Some(outcome)
    }

    fn plan_fast_simple_tap_mana(
        &self,
        player: vizier_core::PlayerId,
        sources: &[ManaAbilityActivation],
    ) -> Option<(
        Vec<crate::state::MagicEventKind>,
        Vec<crate::state::ManaUnit>,
    )> {
        use crate::state::{
            CardSubstrate, ComponentArrangement, MagicEventKind, ManaExpiry, ManaUnit,
            ObjectReference, ObjectRole, ZoneKind,
        };
        let battlefield = self.location(ZoneKind::Battlefield, None);
        let ts = self.state.next_timestamp;
        let next_event = self.state.next_event;
        let marks_producers = self.pack.marks_mana_producers();
        let query = self.rules_query();
        let mut mutations = Vec::with_capacity(sources.len() + 1);
        let mut payable = Vec::with_capacity(sources.len());
        for (idx, act) in sources.iter().enumerate() {
            if act.mana_kind.is_some()
                || act.sacrifice.is_some()
                || act.counters_removed.is_some()
                || sources[..idx].iter().any(|prev| prev.source == act.source)
            {
                return None;
            }
            let st = self.state.objects().get(act.source)?;
            if st.location != battlefield
                || !st.counters.is_empty()
                || st
                    .designations
                    .iter()
                    .any(|d| !self.characteristic_rules.history_only(d.kind))
            {
                return None;
            }
            let ObjectRole::Permanent(before_perm) = &st.role else {
                return None;
            };
            if before_perm.phased_out || before_perm.tapped || before_perm.base_controller != player
            {
                return None;
            }
            let src_card = st.representation.card_like()?;
            if src_card.copy.is_some() || src_card.face.face_down.is_some() {
                return None;
            }
            let CardSubstrate::Components {
                arrangement: ComponentArrangement::Single { .. },
                ..
            } = &src_card.substrate
            else {
                return None;
            };
            let tap = self
                .pack
                .face_spell_info(src_card.face.face)?
                .simple_tap_mana?;
            if tap.ordinal != act.ability_ordinal
                || tap.amount != 1
                || (tap.is_creature
                    && !query.continuously_controlled_since_controllers_turn(act.source, player))
            {
                return None;
            }
            let restrictions = if marks_producers {
                super::mana_unit_restrictions::simple_producer_restrictions(
                    tap.is_basic_land,
                    tap.is_creature,
                )?
            } else {
                Vec::new()
            };
            let mut after_perm = before_perm.clone();
            after_perm.set_tapped(true, ts);
            mutations.push(MagicEventKind::PermanentChanged {
                object: act.source,
                before: before_perm.clone(),
                after: after_perm,
                tapped_by: Some(player),
            });
            payable.push(ManaUnit {
                kind: tap.kind,
                amount: crate::state::GameInt::new(1),
                source: ObjectReference::Live(act.source),
                produced_by: next_event,
                restrictions,
                cast_only: None,
                riders: Vec::new(),
                snow: tap.is_snow,
                expires: ManaExpiry::Step,
            });
        }
        Some((mutations, payable))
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
            || matches!(
                self.active_game().status,
                GameInstanceStatus::Complete { .. }
            )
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
        let static_free = self.rules_query().has_static_free_battlefield();
        let ability = self.effective_activated_ability_definition(
            activation.source,
            activation.ability_ordinal,
        )?;
        if super::web_slinging::ability(self, activation.source)
            .is_some_and(|cost| cost.id == ability.id)
            || super::surge::ability(self, activation.source)
                .is_some_and(|surge| surge.id == ability.id)
            || super::emerge::ability(self, activation.source)
                .is_some_and(|emerge| emerge.id == ability.id)
            || ability.activation.as_ref().is_none_or(|def| {
                def.is_mana_ability
                    && !super::activation::mana_ability_needs_activation(
                        self.pack.catalog(),
                        ability,
                    )
            })
            || !self.activation_source_can_pay(meta.player, activation, ability)
        {
            return None;
        }
        let subject = InFlightSubject::ActivatedAbility(activation);
        if self
            .announcement_choices(meta.player, activation)
            .offered
            .is_some()
            || ability.announcement_mode_choice().is_some()
            || self.subject_has_variable_cost(subject)
            || super::random_targets::drawn(self, subject)
            || self.subject_requires_cost_choice(subject)
        {
            return None;
        }
        let empty = StackChoices::default();
        if self.pack.has_phyrexian_costs
            && (!static_free
                || ability
                    .activation
                    .as_ref()
                    .is_some_and(|def| def.mana_cost.is_some()))
            && self
                .phyrexian_life_payment_plan(meta.player, activation, &empty, &[], &[], &[])
                .is_some()
        {
            return None;
        }
        let mut choices = StackChoices::default();
        let mut target_validated_fast = false;
        if let Some(target_ref) = target {
            let fast_group = (static_free && self.target_division_total(subject, &empty).is_none())
                .then(|| {
                    self.rules_query().try_fast_single_target_legal(
                        ability,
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
                    target_validated_fast = true;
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
                    target_validated_fast = true;
                }
            }
        } else if ability.targets.is_empty() {
            target_validated_fast = self.target_division_total(subject, &empty).is_none();
        } else if !self.legal_target_groups_for_subject(subject).is_empty() {
            return None;
        }
        let choices_ok = if target_validated_fast {
            let ok = self
                .validate_in_flight_variables(subject, meta.player, &choices)
                .is_ok()
                && self.validate_in_flight_modes(subject, &choices).is_ok();
            if crate::state::verifying_memos() {
                assert_eq!(
                    ok,
                    self.validate_in_flight_choices(subject, meta.player, &choices)
                        .is_ok(),
                    "fast simple activation choice validation disagreed with full validation"
                );
            }
            ok
        } else {
            self.validate_in_flight_choices(subject, meta.player, &choices)
                .is_ok()
        };
        if !choices_ok {
            return Some(rejected(CommandRejection::CannotPay));
        }
        if !self.additional_costs_have_completion(meta.player, subject, &choices) {
            return Some(rejected(CommandRejection::CannotPay));
        }
        let _fences = UnhashedFences::enter();
        Some(self.finish_activation_with_sources(meta, activation, &choices, sources, None, false))
    }
}
