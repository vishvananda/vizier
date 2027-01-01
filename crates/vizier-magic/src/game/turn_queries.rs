//! Untap choices share the same borrowed queries over live or staged state.

use vizier_content_magic::{
    BasicLandType, GrantedKeyword, PermanentType, StaticRestriction, UntapLimited,
    UntapRestrictionSubject,
};
use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::query::RulesQuery;
use super::turn::{
    LiveStaticRestriction, UntapChoice, UntapMaximum, UntapSelectionProgress, UntapStepPlan,
};
use super::{EngineFault, ExecutionMode, MagicEngine};
use crate::state::{MagicEventKind, MagicState, ObjectReference, ObjectRole, ZoneKind};

impl MagicEngine {
    /// Reports an active effect that prevents this permanent from untapping
    /// in its controller's untap step.
    ///
    /// # Errors
    /// Propagates proposal index errors.
    pub fn audit_temporary_untap_restriction(
        &self,
        object: ObjectId,
        controller: PlayerId,
    ) -> Result<bool, crate::state::ProposalError> {
        crate::state::untap_step_restricted(&self.state, object, controller, false)
    }

    pub(in crate::game) fn object_has_permanent_type(
        &self,
        object: ObjectId,
        permanent_type: PermanentType,
    ) -> Result<bool, EngineFault> {
        self.rules_query()
            .object_has_permanent_type(object, permanent_type)
    }

    pub(super) fn live_static_restrictions(
        &self,
    ) -> Result<super::turn::LiveStaticRestrictions, EngineFault> {
        let _span = crate::state::profile::span("live_static_restrictions");
        let query = self.rules_query();
        if !crate::state::verifying_memos() && query.has_static_free_battlefield() {
            return Ok(super::turn::LiveStaticRestrictions::EMPTY);
        }
        if let Some(restrictions) = super::payment_memo::live_static_restrictions(&self.state) {
            if crate::state::verifying_memos() {
                let fresh = super::turn::LiveStaticRestrictions::from_vec(
                    query.live_static_restrictions_with_query(&mut self.characteristic_query())?,
                );
                crate::state::check_memo("live static restrictions", &restrictions, &fresh);
            }
            return Ok(restrictions);
        }
        let restrictions = super::turn::LiveStaticRestrictions::from_vec(
            query.live_static_restrictions_with_query(&mut self.characteristic_query())?,
        );
        super::payment_memo::remember_live_static_restrictions(&self.state, restrictions.clone());
        Ok(restrictions)
    }

    pub(super) fn untap_selection_progress(
        &self,
        plan: &UntapStepPlan,
        chosen: Vec<ObjectId>,
    ) -> Result<UntapSelectionProgress, EngineFault> {
        plan.query(self).untap_selection_progress(plan, chosen)
    }
}

impl RulesQuery<'_> {
    pub(in crate::game) fn object_has_permanent_type(
        &self,
        object: ObjectId,
        permanent_type: PermanentType,
    ) -> Result<bool, EngineFault> {
        let card_type = self
            .pack
            .catalog()
            .registries
            .card_types
            .id_for(permanent_type.oracle_name())
            .ok_or(EngineFault::Characteristics)?;
        let characteristics = self
            .current_characteristics_shared(object)
            .map_err(|_| EngineFault::Characteristics)?;
        Ok(characteristics.type_line.card_types.contains(&card_type))
    }

    pub(in crate::game) fn object_has_basic_land_type(
        &self,
        object: ObjectId,
        land_type: BasicLandType,
    ) -> Result<bool, EngineFault> {
        let subtype = self
            .pack
            .catalog()
            .registries
            .subtypes
            .id_for(land_type.oracle_name())
            .ok_or(EngineFault::Characteristics)?;
        let characteristics = self
            .current_characteristics_shared(object)
            .map_err(|_| EngineFault::Characteristics)?;
        Ok(characteristics.type_line.subtypes.contains(&subtype))
    }

    pub(in crate::game) fn object_has_keyword(
        &self,
        object: ObjectId,
        keyword: GrantedKeyword,
    ) -> Result<bool, EngineFault> {
        let keyword = self
            .pack
            .catalog()
            .registries
            .keywords
            .id_for(keyword.oracle_name())
            .ok_or(EngineFault::Characteristics)?;
        let characteristics = self
            .current_characteristics_shared(object)
            .map_err(|_| EngineFault::Characteristics)?;
        Ok(characteristics.keywords.contains(&keyword))
    }

    pub(super) fn live_static_restrictions(
        &self,
    ) -> Result<super::turn::LiveStaticRestrictions, EngineFault> {
        if !crate::state::verifying_memos() && self.has_static_free_battlefield() {
            return Ok(super::turn::LiveStaticRestrictions::EMPTY);
        }
        let state = self.magic_state();
        let is_active = self.address() == state.active_flow_address();
        if is_active
            && let Some(restrictions) = super::payment_memo::live_static_restrictions(state)
        {
            if crate::state::verifying_memos() {
                let fresh = super::turn::LiveStaticRestrictions::from_vec(
                    self.live_static_restrictions_with_query(
                        &mut self.reference_characteristic_query(),
                    )?,
                );
                crate::state::check_memo("live static restrictions", &restrictions, &fresh);
            }
            return Ok(restrictions);
        }
        let restrictions = super::turn::LiveStaticRestrictions::from_vec(
            self.live_static_restrictions_with_query(&mut self.reference_characteristic_query())?,
        );
        if is_active {
            super::payment_memo::remember_live_static_restrictions(state, restrictions.clone());
        }
        Ok(restrictions)
    }

    fn live_static_restrictions_with_query(
        &self,
        query: &mut super::query::ScopedCharacteristicQuery<'_>,
    ) -> Result<Vec<LiveStaticRestriction>, EngineFault> {
        let mut restrictions = Vec::new();
        // A face-up scheme or plane states its rules from the command zone
        // (rules 901.7 and 904.8). The emblems have their own pass.
        let battlefield =
            self.battlefield_ability_sources(self.location(ZoneKind::Battlefield, None));
        let face_up = super::triggers::step_sources::face_up_cards(*self);
        for source in battlefield.iter().copied().chain(face_up) {
            let Some(object) = self.object(source) else {
                continue;
            };
            let (permanent, timestamp) = match &object.role {
                ObjectRole::Permanent(permanent) if !permanent.phased_out => {
                    (Some(permanent), permanent.battlefield_timestamp)
                }
                ObjectRole::ZoneCard => (None, object.entered_location_at),
                ObjectRole::Permanent(_)
                | ObjectRole::Spell(_)
                | ObjectRole::StackAbility(_)
                | ObjectRole::InherentAbility(_)
                | ObjectRole::Emblem { .. } => continue,
            };
            let characteristics = query
                .derive_shared(source)
                .map_err(|_| EngineFault::Characteristics)?;
            for ability in characteristics
                .abilities
                .iter()
                .filter_map(|ability| self.pack.catalog().ability(*ability))
            {
                let mut rules = self.pack.ability_static_restrictions(ability).peekable();
                if rules.peek().is_none()
                    || !self.static_guard_holds(source, ability.programs.condition)?
                {
                    continue;
                }
                restrictions.extend(
                    rules
                        .map(|(program, restriction)| {
                            (
                                program,
                                super::text_words::static_restriction(
                                    *self,
                                    &ObjectReference::Live(source),
                                    restriction.clone(),
                                ),
                            )
                        })
                        .filter(|(_, restriction)| match restriction {
                            StaticRestriction::UntapMaximum {
                                source_tap_condition,
                                ..
                            } => permanent.is_some_and(|permanent| {
                                super::trigger_condition::source_holds(
                                    *source_tap_condition,
                                    permanent,
                                )
                            }),
                            _ => true,
                        })
                        .map(|(program, restriction)| LiveStaticRestriction {
                            source,
                            fixed_player: None,
                            effect: None,
                            program,
                            timestamp,
                            restriction,
                        }),
                );
            }
        }
        self.emblem_static_restrictions(&mut restrictions)?;
        super::player_rule_effect::restrictions(*self, &mut restrictions)?;
        Ok(restrictions)
    }

    /// The player rules of the emblems in the command zone (rule 113.6).
    /// "You" is the player who has the emblem. One visit of each object there.
    fn emblem_static_restrictions(
        &self,
        restrictions: &mut Vec<LiveStaticRestriction>,
    ) -> Result<(), EngineFault> {
        let Some(command) = self.optional_location(ZoneKind::Command, None) else {
            return Ok(());
        };
        for source in self.objects_in(command) {
            let Some(object) = self.object(*source) else {
                continue;
            };
            let ObjectRole::Emblem { controller } = object.role else {
                continue;
            };
            let Some(face) =
                crate::state::emblem::object_template(self.pack, object).and_then(|definition| {
                    crate::state::emblem::ability_face(self.pack.catalog(), definition)
                })
            else {
                continue;
            };
            for ability in face
                .abilities
                .iter()
                .filter_map(|ability| self.pack.catalog().ability(*ability))
            {
                let mut rules = self.pack.ability_static_restrictions(ability).peekable();
                // An emblem has a controller but no characteristics to
                // derive (rule 114.3). Its verified guard reads only that
                // player's binding and the current game, never the creator.
                if rules.peek().is_none() {
                    continue;
                }
                if let Some(guard) = ability.programs.condition {
                    crate::state::note_board_read();
                    if !super::condition_program::holds(
                        self.for_guard(&[]),
                        guard,
                        &ObjectReference::Live(*source),
                        controller,
                    )? {
                        continue;
                    }
                }
                restrictions.extend(rules.map(|(program, restriction)| LiveStaticRestriction {
                    source: *source,
                    fixed_player: Some(controller),
                    effect: None,
                    program,
                    timestamp: object.created_at,
                    restriction: restriction.clone(),
                }));
            }
        }
        Ok(())
    }
}

pub(super) struct UntapQuery<'a> {
    pub(super) rules: RulesQuery<'a>,
    checked: bool,
}

impl<'a> UntapQuery<'a> {
    pub(super) fn new(engine: &'a MagicEngine, state: Option<&'a MagicState>) -> Self {
        Self {
            rules: engine
                .query_environment()
                .query(state.unwrap_or(&engine.state)),
            checked: engine.execution_mode == ExecutionMode::Checked,
        }
    }

    pub(super) fn untap_active_permanents(
        &self,
        active: PlayerId,
        restrictions: &[LiveStaticRestriction],
        limits: &[UntapMaximum],
        chosen: &[ObjectId],
        kept_tapped: &[ObjectId],
        mutations: &mut Vec<MagicEventKind>,
    ) -> Result<(), EngineFault> {
        for object in self
            .rules
            .objects_in(self.rules.location(ZoneKind::Battlefield, None))
        {
            let Some(ObjectRole::Permanent(before)) =
                self.rules.object(*object).map(|value| value.role.clone())
            else {
                continue;
            };
            if before.phased_out || !before.tapped {
                continue;
            }
            // The restrictions of an untap step bind the player whose step it
            // is. A permanent of another player untaps only by a permission
            // (rule 502.3).
            let untaps = if self.rules.controller(*object) == Some(active) {
                self.untaps_during_untap_step(*object, restrictions)?
                    && self.allowed_by_untap_maxima(*object, limits, chosen)?
                    && !kept_tapped.contains(object)
            } else {
                // A rule about "that player's next untap step" binds each
                // permanent in that step, whoever controls it.
                super::prohibition::untaps_in_other_steps(self.rules, restrictions, *object)?
                    && !super::live_rules::keeps_tapped_in_named_step(self.rules, *object, active)
            };
            if untaps {
                // "During its controller's untap step": an untap in the
                // step of another player is not replaced.
                let controllers_step = self.rules.controller(*object) == Some(active);
                let replacement = restrictions.iter().find_map(|restriction| {
                    let StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                        subject: UntapRestrictionSubject::PermanentsWithCounter { counter },
                    } = restriction.restriction
                    else {
                        return None;
                    };
                    let kind = super::source_counter::kind_id(counter);
                    let count = self
                        .rules
                        .object(*object)
                        .and_then(|value| value.counters.get(&kind).copied())
                        .unwrap_or(CheckedI64::ZERO);
                    (controllers_step && count.get() > 0).then_some((kind, count))
                });
                if let Some((counter, count)) = replacement {
                    mutations.push(MagicEventKind::ObjectCounterChanged {
                        object: *object,
                        kind: counter,
                        before: count,
                        after: CheckedI64::ZERO,
                        by: None,
                    });
                    continue;
                }
                if let Some(event) = super::trigger_tapped::mutation(
                    self.rules,
                    None,
                    &crate::state::TargetRef::Object(*object),
                    false,
                )? {
                    mutations.push(event);
                }
            }
        }
        super::untap_step_restriction::finish_controller_untap(self.rules, active, mutations);
        Ok(())
    }

    fn eligible_untap_candidates(
        &self,
        active: PlayerId,
        restrictions: &[LiveStaticRestriction],
    ) -> Result<Vec<ObjectId>, EngineFault> {
        let mut candidates = Vec::new();
        for object in self
            .rules
            .objects_in(self.rules.location(ZoneKind::Battlefield, None))
        {
            let tapped = self.rules.object(*object).is_some_and(|object| {
                matches!(&object.role, ObjectRole::Permanent(permanent)
                    if permanent.tapped && !permanent.phased_out)
            });
            if tapped
                && self.rules.controller(*object) == Some(active)
                && self.untaps_during_untap_step(*object, restrictions)?
            {
                candidates.push(*object);
            }
        }
        candidates.sort_unstable();
        Ok(candidates)
    }

    pub(super) fn optional_untap_sources(
        &self,
        active: PlayerId,
        restrictions: &[LiveStaticRestriction],
    ) -> Result<Vec<ObjectId>, EngineFault> {
        let mut sources = restrictions
            .iter()
            .filter(|restriction| {
                restriction.restriction == StaticRestriction::MayChooseNotToUntapSource
            })
            .map(|restriction| restriction.source)
            .collect::<Vec<_>>();
        sources.sort_unstable();
        sources.dedup();
        sources.retain(|source| {
            self.rules.controller(*source) == Some(active)
                && self.rules.object(*source).is_some_and(|object| {
                    matches!(&object.role, ObjectRole::Permanent(permanent)
                        if permanent.tapped && !permanent.phased_out)
                })
        });
        let mut eligible = Vec::new();
        for source in sources {
            if self.untaps_during_untap_step(source, restrictions)? {
                eligible.push(source);
            }
        }
        Ok(eligible)
    }

    pub(super) fn untap_selection_progress(
        &self,
        plan: &UntapStepPlan,
        mut chosen: Vec<ObjectId>,
    ) -> Result<UntapSelectionProgress, EngineFault> {
        if plan.skip_untap {
            return Ok(UntapSelectionProgress::Complete(Vec::new()));
        }
        let eligible = self.eligible_untap_candidates(plan.next, &plan.restrictions)?;
        chosen.sort_unstable();
        if chosen.windows(2).any(|objects| objects[0] == objects[1])
            || chosen.iter().any(|object| !eligible.contains(object))
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        for object in &chosen {
            let mut constrained = false;
            for limit in &plan.limits {
                constrained |= self.untap_limit_counts(*object, limit.permanents)?;
            }
            if !constrained {
                return Err(EngineFault::InvalidInFlightCursor);
            }
        }
        for limit in &plan.limits {
            let selected_count = self.count_matching_permanents(&chosen, limit.permanents)?;
            if selected_count > usize::from(limit.maximum) {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            if selected_count == usize::from(limit.maximum) {
                continue;
            }
            let mut candidates = Vec::new();
            for object in &eligible {
                if chosen.contains(object)
                    || !self.untap_limit_counts(*object, limit.permanents)?
                    || !self.selection_respects_limits(*object, &chosen, &plan.limits)?
                {
                    continue;
                }
                candidates.push(*object);
            }
            // No decision is open when one limit takes each candidate.
            if plan.limits.len() == 1
                && candidates.len() <= usize::from(limit.maximum) - selected_count
            {
                chosen.append(&mut candidates);
                chosen.sort_unstable();
                continue;
            }
            match candidates.as_slice() {
                [] => {}
                [only] => {
                    chosen.push(*only);
                    chosen.sort_unstable();
                }
                _ => {
                    return Ok(UntapSelectionProgress::Choice(UntapChoice {
                        limit: *limit,
                        candidates,
                        chosen,
                    }));
                }
            }
        }
        Ok(UntapSelectionProgress::Complete(chosen))
    }

    fn untap_limit_counts(
        &self,
        object: ObjectId,
        permanents: UntapLimited,
    ) -> Result<bool, EngineFault> {
        if let Some(permanent_type) = permanents.permanent_type
            && !self
                .rules
                .object_has_permanent_type(object, permanent_type)?
        {
            return Ok(false);
        }
        if !permanents.nonbasic {
            return Ok(true);
        }
        let basic = self
            .rules
            .pack
            .supertype_id(vizier_content_magic::Supertype::Basic);
        let characteristics = self
            .rules
            .current_characteristics_shared(object)
            .map_err(|_| EngineFault::Characteristics)?;
        Ok(basic.is_none_or(|basic| !characteristics.type_line.supertypes.contains(&basic)))
    }

    fn count_matching_permanents(
        &self,
        objects: &[ObjectId],
        permanents: UntapLimited,
    ) -> Result<usize, EngineFault> {
        objects.iter().try_fold(0_usize, |count, object| {
            Ok(count + usize::from(self.untap_limit_counts(*object, permanents)?))
        })
    }

    fn selection_respects_limits(
        &self,
        candidate: ObjectId,
        chosen: &[ObjectId],
        limits: &[UntapMaximum],
    ) -> Result<bool, EngineFault> {
        for limit in limits {
            if self.untap_limit_counts(candidate, limit.permanents)?
                && self.count_matching_permanents(chosen, limit.permanents)?
                    >= usize::from(limit.maximum)
            {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn allowed_by_untap_maxima(
        &self,
        object: ObjectId,
        limits: &[UntapMaximum],
        chosen: &[ObjectId],
    ) -> Result<bool, EngineFault> {
        for limit in limits {
            if self.untap_limit_counts(object, limit.permanents)? {
                return Ok(chosen.contains(&object));
            }
        }
        Ok(true)
    }

    fn untaps_during_untap_step(
        &self,
        object: ObjectId,
        restrictions: &[LiveStaticRestriction],
    ) -> Result<bool, EngineFault> {
        let characteristics = self
            .rules
            .current_characteristics_shared(object)
            .map_err(|_| EngineFault::Characteristics)?;
        self.untaps_with_characteristics(object, restrictions, &characteristics)
    }

    /// Shared untap rule predicate, also usable with settled characteristics
    /// when an evaluator asks what remains after temporary boosts expire.
    pub(in crate::game) fn untaps_with_characteristics(
        &self,
        object: ObjectId,
        restrictions: &[LiveStaticRestriction],
        characteristics: &crate::state::CurrentCharacteristics,
    ) -> Result<bool, EngineFault> {
        if !self.checked
            && restrictions.is_empty()
            && !crate::state::verifying_memos()
            && self.rules.has_static_free_battlefield()
        {
            return Ok(true);
        }
        if restrictions
            .iter()
            .any(|restriction| restriction.restriction == StaticRestriction::PlayersSkipUntapSteps)
            || super::exert::restricts_untap(self.rules, object)
            || self.rules.untap_step_restricted(object, self.checked)?
            || super::prohibition::keeps_tapped(self.rules, restrictions, object)
            || self
                .rules
                .controller(object)
                .is_some_and(|player| super::live_rules::keeps_tapped(self.rules, object, player))
        {
            return Ok(false);
        }
        if restrictions.iter().any(|restriction| {
            matches!(
                restriction.restriction,
                StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                    subject: UntapRestrictionSubject::Source,
                }
            ) && restriction.source == object
        }) {
            return Ok(false);
        }
        if restrictions.iter().any(|restriction| {
            let StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                subject: UntapRestrictionSubject::SourceIfCounter { counter },
            } = restriction.restriction
            else {
                return false;
            };
            restriction.source == object
                && self.rules.object(object).is_some_and(|state| {
                    state
                        .counters
                        .get(&super::source_counter::kind_id(counter))
                        .is_some_and(|count| count.get() > 0)
                })
        }) {
            return Ok(false);
        }
        if restrictions.iter().any(|restriction| {
            let StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                subject: UntapRestrictionSubject::AttachedObjectIfSourceCounter { counter },
            } = restriction.restriction
            else {
                return false;
            };
            self.rules.attached_object(restriction.source) == Some(object)
                && self.rules.object(restriction.source).is_some_and(|state| {
                    state
                        .counters
                        .get(&super::source_counter::kind_id(counter))
                        .is_some_and(|count| count.get() > 0)
                })
        }) {
            return Ok(false);
        }
        if restrictions.iter().any(|restriction| {
            matches!(
                restriction.restriction,
                StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                    subject: UntapRestrictionSubject::AttachedObject,
                }
            ) && self.rules.attached_object(restriction.source) == Some(object)
        }) {
            return Ok(false);
        }
        if restrictions.iter().any(|restriction| {
            let StaticRestriction::DoesNotUntapDuringControllersUntapStep { subject } =
                restriction.restriction
            else {
                return false;
            };
            let restricted_object = match subject {
                UntapRestrictionSubject::SourceIfAttackedDuringControllersLastTurn
                    if restriction.source == object =>
                {
                    Some(object)
                }
                UntapRestrictionSubject::AttachedObjectIfAttackedDuringControllersLastTurn => {
                    self.rules.attached_object(restriction.source)
                }
                _ => None,
            };
            restricted_object == Some(object)
                && super::turn_query_attack_history::object_attacked_during_controllers_last_turn(
                    &self.rules,
                    object,
                )
        }) {
            return Ok(false);
        }
        for restriction in restrictions {
            if let StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                subject:
                    UntapRestrictionSubject::PermanentTypeAndColor {
                        permanent_type,
                        color,
                    },
            } = restriction.restriction
                && self
                    .rules
                    .object_has_permanent_type(object, permanent_type)?
                && characteristics.colors.contains(color)
            {
                return Ok(false);
            }
            if let StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                subject:
                    UntapRestrictionSubject::PermanentTypeAndBasicLandType {
                        permanent_type,
                        land_type,
                    },
            } = restriction.restriction
                && self
                    .rules
                    .object_has_permanent_type(object, permanent_type)?
                && self.rules.object_has_basic_land_type(object, land_type)?
            {
                return Ok(false);
            }
            if let StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                subject: UntapRestrictionSubject::CreatureWithoutKeyword { keyword },
            } = restriction.restriction
                && self
                    .rules
                    .object_has_permanent_type(object, PermanentType::Creature)?
                && !self.rules.object_has_keyword(object, keyword)?
            {
                return Ok(false);
            }
            if let StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                subject:
                    UntapRestrictionSubject::PermanentTypeAndKeyword {
                        permanent_type,
                        keyword,
                    },
            } = restriction.restriction
                && self
                    .rules
                    .object_has_permanent_type(object, permanent_type)?
                && self.rules.object_has_keyword(object, keyword)?
            {
                return Ok(false);
            }
        }
        let Some(minimum_power) = restrictions
            .iter()
            .filter_map(|restriction| match restriction.restriction {
                StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                    subject: UntapRestrictionSubject::CreaturePowerAtLeast { minimum_power },
                } => Some(minimum_power),
                _ => None,
            })
            .min()
        else {
            return Ok(true);
        };
        let creature_type = self
            .rules
            .pack
            .creature_type()
            .ok_or(EngineFault::Characteristics)?;
        Ok(!characteristics
            .type_line
            .card_types
            .contains(&creature_type)
            || characteristics
                .power
                .is_none_or(|power| power < CheckedI64::new(minimum_power)))
    }
}
