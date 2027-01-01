#[path = "cast_target_restrictions.rs"]
mod cast_target_restrictions;
use crate::state::MagicCost as _;
use std::collections::BTreeSet;

use vizier_core::{CheckedI64, ObjectId, PlayerId, StateRevision};

use super::collect_evidence_cast::finish_plan;
use super::command::{faulted, rejected};
use super::mana::spend_mana;
use super::{
    CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
    ManaAbilityActivation, PendingTargetDecision, PendingTargetGroup, Target,
};
use crate::state::{
    CostAdjustment, CostStage, LockedCost, MagicEventKind, ObjectReference, ObjectRole,
    PermanentState, PriorityState, RulesSource, StackChoices, ZoneChangeContext, ZoneChangeRequest,
    ZoneKind, propose_zone_changes,
};

#[path = "actions_cast_mana.rs"]
mod cast_mana;
#[path = "actions_flagbearer_targeting.rs"]
mod flagbearer_targeting;
#[path = "actions_in_flight_subject.rs"]
mod in_flight_subject;
#[path = "actions_in_flight_validation.rs"]
mod in_flight_validation;
#[cfg(test)]
pub(super) use in_flight_validation::assert_division_regressions;
#[path = "actions_replacement.rs"]
mod replacement;
#[path = "actions_target_authority.rs"]
mod target_authority;

#[derive(Clone, Copy)]
pub(super) struct TargetOfferBindings<'a> {
    pub(super) observation: super::query::TargetObservation,
    pub(super) variables:
        Option<&'a std::collections::BTreeMap<crate::state::VariableId, crate::state::GameInt>>,
    pub(super) modes: Option<&'a [crate::state::ModeId]>,
    pub(super) choices: Option<&'a StackChoices>,
    pub(super) source_colors: Option<vizier_content_magic::ColorSet>,
}

impl MagicEngine {
    pub(super) fn play_land(&mut self, meta: MagicCommandMeta, object: ObjectId) -> MagicOutcome {
        self.play_land_selected_face(meta, object, None)
    }

    pub(super) fn play_back_face(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
    ) -> MagicOutcome {
        let Some(definition) = self.card_definition(object) else {
            return rejected(CommandRejection::NotCard);
        };
        let Some(card) = self.pack.catalog().card(definition) else {
            return rejected(CommandRejection::NotCard);
        };
        if self.pack.cast_back_face(definition).is_none() || card.faces.len() != 2 {
            return rejected(CommandRejection::NotLand);
        }
        let back = card.faces[1];
        if self.pack.is_land_face(back) {
            self.play_land_selected_face(meta, object, Some(back))
        } else if let Some(modes) = super::offered_cost::election(
            self,
            meta.player,
            super::in_flight::InFlightSubject::CastBack(object),
        ) {
            super::offered_cost::begin(
                self,
                meta,
                super::in_flight::InFlightSubject::CastBack(object),
                modes,
            )
        } else {
            self.begin_cast_selected_face(meta, object, true, StackChoices::default(), false)
        }
    }

    fn play_land_selected_face(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        selected_face: Option<vizier_content_magic::FaceDefId>,
    ) -> MagicOutcome {
        // A land is a sorcery-speed play, so the main phase is part of the
        // rule and not only priority with an empty stack. `can_offer_land`
        // already used this predicate; the command handler did not, so the
        // engine accepted a land drop the client would never have offered.
        if self.priority_holder() != Some(meta.player) || !self.sorcery_timing(meta.player) {
            return rejected(CommandRejection::LandTiming);
        }
        if selected_face.is_none()
            && let Some(outcome) = self.try_commit_settled_land_play(meta, object)
        {
            return outcome;
        }
        self.play_land_selected_face_slow(meta, object, selected_face)
    }

    #[cold]
    #[inline(never)]
    fn play_land_selected_face_slow(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        selected_face: Option<vizier_content_magic::FaceDefId>,
    ) -> MagicOutcome {
        if !super::exile_play_permission::land_origin_allowed(self, meta.player, object) {
            return rejected(CommandRejection::NotInHand);
        }
        let Some(definition) = self.card_definition(object) else {
            return rejected(CommandRejection::NotCard);
        };
        let selected_is_land = selected_face.is_some_and(|face| {
            self.pack.catalog().card(definition).is_some_and(|card| {
                card.layout == vizier_content_magic::Layout::ModalDfc
                    && card.faces.contains(&face)
                    && self.pack.is_land_face(face)
            })
        });
        if !(selected_is_land || (selected_face.is_none() && self.pack.is_land(definition))) {
            return rejected(CommandRejection::NotLand);
        }
        match self.players_can_play_lands() {
            Ok(true) => {}
            Ok(false) => return rejected(CommandRejection::LandTiming),
            Err(error) => return faulted(error),
        }
        match self.lands_can_enter_battlefield() {
            Ok(true) => {}
            Ok(false) => return rejected(CommandRejection::LandTiming),
            Err(error) => return faulted(error),
        }
        match self.original_expansion_action_allowed(definition) {
            Ok(true) => {}
            Ok(false) => return rejected(CommandRejection::LandTiming),
            Err(error) => return faulted(error),
        }
        if !self.land_play_allowed(meta.player) {
            return rejected(CommandRejection::LandLimit);
        }
        if self.described_land_prohibited(meta.player, object, selected_face) {
            return rejected(CommandRejection::LandTiming);
        }
        if super::land_entry_values::choices(self, object, selected_face, meta.player, &[])
            .is_some_and(|choices| !choices.is_empty())
        {
            return super::land_entry_values::start(self, meta, object, selected_face);
        }
        self.commit_land_entry(meta, object, selected_face, Vec::new(), None)
    }

    pub(super) fn commit_land_entry(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        selected_face: Option<vizier_content_magic::FaceDefId>,
        designations: Vec<crate::state::DesignationState>,
        copy: Option<&crate::state::CopyState>,
    ) -> MagicOutcome {
        let play = super::entry_operations::LandPlay {
            card: object,
            player: meta.player,
            face: selected_face,
            designations: &designations,
            copy,
        };
        match super::entry_operations::play_land(self, meta, &play) {
            Ok(Some(outcome)) => return outcome,
            Ok(None) => {}
            Err(error) => return faulted(error),
        }
        let mut events = match super::land_play_permission::entry_events(
            self,
            meta.player,
            object,
            selected_face,
            designations,
            copy,
        ) {
            Ok(Some(events)) => events,
            Ok(None) => return rejected(CommandRejection::LandTiming),
            Err(error) => return faulted(error),
        };
        events.push(self.reset_priority_mutation(meta.player));
        self.commit(
            meta,
            RulesSource::Object(ObjectReference::Live(object)),
            events,
        )
    }

    pub(in crate::game) fn plain_hand_spell_info(
        &self,
        player: Option<PlayerId>,
        object: ObjectId,
    ) -> Option<crate::cardpack::runtime_index::FaceSpellInfo> {
        if self.active_flow().stack.resolving.is_some()
            || !self.state.active_instance().designations.is_empty()
            || !self.rules_query().has_static_free_battlefield()
            || !self
                .objects_in(self.location(ZoneKind::Command, None))
                .is_empty()
        {
            return None;
        }
        let state = self.state.active_object(object)?;
        if state
            .designations
            .iter()
            .any(|d| !self.characteristic_rules.history_only(d.kind))
        {
            return None;
        }
        let region = self
            .state
            .active_instance()
            .regions
            .get(state.location.region)?;
        if region.kind != ZoneKind::Hand {
            return None;
        }
        let crate::state::RegionScope::Player(owner) = region.scope else {
            return None;
        };
        if let Some(player) = player
            && owner != player
        {
            return None;
        }
        if self
            .player(owner)
            .is_some_and(|player_state| !player_state.designations.is_empty())
        {
            return None;
        }
        let card = state.representation.card_like()?;
        if card.copy.is_some() || card.face.face_down.is_some() {
            return None;
        }
        let top = card.top_component();
        let (crate::state::CardSubstrate::Components { definition, .. }
        | crate::state::CardSubstrate::Virtual { definition, .. }) = &top.substrate
        else {
            return None;
        };
        let info = self.pack.face_spell_info(top.face.face)?;
        // The rules of a cast that an instruction demands differ: another
        // player pays, and no one can take the cast back.
        let subject = super::in_flight::InFlightSubject::Cast(object);
        (info.card == *definition
            && info.is_plain_hand_spell
            && !super::controlled_play::is_instructed_cast(self, subject))
        .then_some(info)
    }

    pub(super) fn begin_cast(&mut self, meta: MagicCommandMeta, object: ObjectId) -> MagicOutcome {
        if self
            .plain_hand_spell_info(Some(meta.player), object)
            .is_some()
        {
            return self.begin_cast_selected_face(
                meta,
                object,
                false,
                StackChoices::default(),
                false,
            );
        }
        self.begin_cast_slow(meta, object)
    }

    #[cold]
    #[inline(never)]
    fn begin_cast_slow(&mut self, meta: MagicCommandMeta, object: ObjectId) -> MagicOutcome {
        let subject = super::in_flight::InFlightSubject::Cast(object);
        if let Some(modes) = super::offered_cost::election(self, meta.player, subject) {
            return super::offered_cost::begin(self, meta, subject, modes);
        }
        self.begin_cast_without_offered_cost(meta, object)
    }

    #[cold]
    #[inline(never)]
    pub(super) fn begin_cast_without_offered_cost(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
    ) -> MagicOutcome {
        if self
            .plain_hand_spell_info(Some(meta.player), object)
            .is_some()
        {
            return self.begin_cast_selected_face(
                meta,
                object,
                false,
                StackChoices::default(),
                false,
            );
        }
        if super::blitz::can_elect(self, object, meta.player) {
            return super::blitz::begin(self, meta, object);
        }
        if super::freerunning::can_elect(self, object, meta.player) {
            return super::freerunning::begin(self, meta, object);
        }
        if super::prowl::can_elect(self, object, meta.player) {
            return super::prowl::begin(self, meta, object);
        }
        if super::spectacle::can_elect(self, object, meta.player) {
            return super::spectacle::begin(self, meta, object);
        }
        if super::dash::can_elect(self, object, meta.player) {
            return super::dash::begin(self, meta, object);
        }
        if super::casualty::cost(self, object).is_some() {
            return super::casualty::begin(self, meta, object);
        }
        if super::offspring::cost(self, object).is_some() {
            return super::offspring::begin(self, meta, object);
        }
        if super::warp::can_elect(self, object, meta.player) {
            return super::warp::begin(self, meta, object);
        }
        if super::sneak::can_elect(self, object, meta.player) {
            return super::sneak::begin(self, meta, object);
        }
        if super::web_slinging::can_elect(self, object, meta.player) {
            return super::web_slinging::begin(self, meta, object);
        }
        if super::surge::can_elect(self, object, meta.player) {
            return super::surge::begin(self, meta, object);
        }
        // A granted emerge also reaches this election. It applies only to a
        // card without another one.
        if super::emerge::can_elect(self, object, meta.player) {
            return super::emerge::begin(self, meta, object);
        }
        if super::evoke::can_elect(self, object, meta.player) {
            return super::evoke::begin(self, meta, object);
        }
        if let Some(outcome) = super::mutate::begin(self, meta, object) {
            return outcome;
        }
        if super::adventure_layout::is_hand_cast_choice(self, object, meta.player)
            || super::adventure_layout::is_granted_adventure(self, object, meta.player)
            || (self.may_cast_bestowed(meta.player, object)
                && super::bestow::cost_id(self, object).is_some())
        {
            if self.priority_holder() != Some(meta.player) {
                return rejected(CommandRejection::NoPriority);
            }
            let modes = if super::adventure_layout::is_hand_cast_choice(self, object, meta.player)
                || super::adventure_layout::is_granted_adventure(self, object, meta.player)
            {
                super::adventure_layout::face_modes(
                    self,
                    meta.player,
                    object,
                    &StackChoices::default(),
                )
            } else {
                super::adventure_layout::hand_cast_modes(&self.pack, self.card_definition(object))
            };
            let subject = super::in_flight::InFlightSubject::Cast(object);
            let cursor = match super::in_flight::InFlightAction::for_subject_modes(
                &self.state,
                meta,
                subject,
                1,
                1,
                modes,
            ) {
                Ok(value) => value,
                Err(error) => return faulted(error),
            };
            self.in_flight = Some(cursor);
            return self.pending_mode_decision().map_or_else(
                || faulted(EngineFault::DecisionRouting),
                MagicOutcome::SuspendedModes,
            );
        }
        self.begin_cast_with_face_choice(meta, object, StackChoices::default())
    }

    pub(super) fn begin_cast_with_face_choice(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        choices: StackChoices,
    ) -> MagicOutcome {
        self.begin_cast_selected_face(meta, object, false, choices, false)
    }

    pub(super) fn begin_miracle_cast(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
    ) -> MagicOutcome {
        if super::miracle::cast_source(self, object, meta.player).is_none() {
            return rejected(CommandRejection::NotInHand);
        }
        self.begin_cast_selected_face(meta, object, false, StackChoices::default(), true)
    }

    pub(super) fn begin_madness_cast(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
    ) -> MagicOutcome {
        if super::madness::cast_source(self, object, meta.player).is_none() {
            return rejected(CommandRejection::NotInHand);
        }
        self.begin_cast_selected_face(meta, object, false, StackChoices::default(), true)
    }

    /// Whether a zone or a permission lets `player` begin to cast `object`.
    pub(super) fn has_cast_permission(
        &self,
        player: PlayerId,
        object: ObjectId,
        back: bool,
        choices: &StackChoices,
    ) -> bool {
        self.can_cast_face_from_hand_or_exile(object, player, back)
            || super::commander_cast::can_cast(self, player, object)
            || super::library_top_permission::can_cast(self, player, object, back)
            || super::escape::can_cast(self, object, player)
            || super::flashback::can_cast(self, object, player)
            || super::graveyard_power_cast::can_cast(self, object, player)
            || super::graveyard_discard::any_discard_permission(self, object, player)
            || (back && super::disturb::can_cast(self, object, player))
            || super::aftermath::can_cast(self, object, player)
            || super::mutate::graveyard_permission(self, object, player, choices)
            || super::graveyard_spell_permission::can_start(self, player, object, back, choices)
    }

    /// Whether some permission lets `player` start a cast of this card.
    pub(super) fn can_announce_cast(&self, player: PlayerId, object: ObjectId) -> bool {
        self.can_play_card_from_hand_or_exile(object, player)
            || self.has_cast_permission(player, object, false, &StackChoices::default())
    }

    /// Whether `player` may cast this card by a permission that sets no cost,
    /// so that the player can pay an alternative cost of the card (rules 118.9
    /// and 118.9a).
    pub(super) fn may_cast_at_an_alternative_cost(
        &self,
        player: PlayerId,
        object: ObjectId,
    ) -> bool {
        self.object_in_player_region(object, ZoneKind::Hand, player)
            || super::commander_cast::can_cast(self, player, object)
            || super::play_permission::casts_for_the_mana_cost(self, player, object)
            || super::graveyard_spell_permission::casts_as_a_permanent_spell(self, player, object)
            || (super::exile_play_permission::allows(self, player, object)
                && !super::foretell::can_cast(self, object, player)
                && !super::airbend::can_cast(self, object, player)
                && !super::plot::can_cast(self, player, object))
    }

    /// Whether each permission for this card of the library or the graveyard
    /// sets its own cost, so that no other alternative cost can be paid.
    pub(super) fn cost_is_set_by_the_permission(&self, player: PlayerId, object: ObjectId) -> bool {
        (super::library_top_permission::is_top(self, player, object)
            || self.object_in_player_region(object, ZoneKind::Graveyard, player))
            && !self.may_cast_at_an_alternative_cost(player, object)
    }

    /// Whether `player` may cast this card bestowed. The spell is then an Aura
    /// and no creature spell (rule 702.103b), so a permission that names a
    /// kind of card is not taken from the card's face.
    pub(super) fn may_cast_bestowed(&self, player: PlayerId, object: ObjectId) -> bool {
        self.object_in_player_region(object, ZoneKind::Hand, player)
            || super::commander_cast::can_cast(self, player, object)
            || super::play_permission::names_no_kind(self, player, object, false)
            || super::graveyard_spell_permission::casts_as_a_permanent_spell(self, player, object)
            || (super::exile_play_permission::allows(self, player, object)
                && !super::foretell::can_cast(self, object, player)
                && !super::airbend::can_cast(self, object, player)
                && !super::plot::can_cast(self, player, object))
    }

    pub(super) fn begin_cast_selected_face(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        back: bool,
        choices: StackChoices,
        madness: bool,
    ) -> MagicOutcome {
        let mut choices = choices;
        choices.waiver_declined |= super::offered_cost::declined(self, object);
        if !super::spell_casting_prohibition::allowed(self.rules_query()) {
            return rejected(CommandRejection::CastTimingRestriction);
        }
        let suspend_cast = super::delayed_free_cast::cast_context(self, object, meta.player)
            .is_some()
            || super::cascade::cast_context(self, object, meta.player).is_some()
            || super::resolution_evaluation::draw_cast::cast_context(self, object, meta.player)
                .is_some();
        if self.priority_holder() != Some(meta.player) && !suspend_cast && !madness {
            return rejected(CommandRejection::NoPriority);
        }
        if !suspend_cast
            && !madness
            && !self.has_cast_permission(meta.player, object, back, &choices)
        {
            return rejected(CommandRejection::NotInHand);
        }
        if madness
            && super::madness::cast_source(self, object, meta.player).is_none()
            && super::miracle::cast_source(self, object, meta.player).is_none()
        {
            return rejected(CommandRejection::NotInHand);
        }
        let Some(definition) = self.card_definition(object) else {
            return rejected(CommandRejection::NotCard);
        };
        if back
            && self.pack.modal_back_face(definition).is_none()
            && vizier_content_magic::prototype_face(self.pack.catalog(), definition).is_none()
            && !super::disturb::can_cast(self, object, meta.player)
            && !super::converted_cast::can_elect(self, object, meta.player)
            // A defeated Siege is cast as its back face (rule 310.12b).
            && !(self.pack.is_battle_card(definition)
                && super::resolution_evaluation::draw_cast::casts_transformed(self))
        {
            return rejected(CommandRejection::NotInHand);
        }
        let selected_back_face = back.then(|| self.pack.cast_back_face(definition)).flatten();
        if back && selected_back_face.is_none() {
            return rejected(CommandRejection::NotCard);
        }
        if selected_back_face.map_or_else(
            || {
                // The elected spell face of a land card is cast.
                self.pack.is_land(definition)
                    && !(choices.modes.first() == Some(&crate::state::ModeId(2))
                        && super::adventure_layout::spell_face(&self.pack, definition).is_some())
            },
            |face| self.pack.is_land_face(face),
        ) {
            return rejected(CommandRejection::CannotCastLand);
        }
        match self.original_expansion_action_allowed(definition) {
            Ok(true) => {}
            Ok(false) => return rejected(CommandRejection::CastTimingRestriction),
            Err(error) => return faulted(error),
        }
        if !self.card_casting_restrictions_allow(meta.player, definition, Some(object)) {
            return rejected(CommandRejection::CastTimingRestriction);
        }
        if self.pack.split_halves(definition).is_some()
            && self
                .in_flight
                .as_ref()
                .is_none_or(|pending| pending.cast_face.is_none())
        {
            return self.suspend_for_split_half(meta, object);
        }
        if !super::aftermath::selected_allowed(self, object, meta.player)
            || !super::fuse::selected_allowed(self, object, meta.player)
        {
            return rejected(CommandRejection::CastTimingRestriction);
        }
        if !super::cascade::selected_face_allowed(self, object, back, meta.player) {
            return rejected(CommandRejection::CastTimingRestriction);
        }
        // Ordinary spells and permanents require sorcery timing. This checks
        // the phase: upstream's
        // permanent test allowed both in upkeep, where casting used to fault
        // while applying events and quarantine the whole match.

        let instant_speed = if let Some(face) =
            selected_back_face.or_else(|| super::prepared::cast_face(self.rules_query(), object))
        {
            self.pack.can_cast_face_at_instant_speed(face)
        } else if self.chose_adventure_face(object) {
            super::adventure_layout::is_instant_face(&self.pack, definition)
        } else if self.pack.split_halves(definition).is_some() {
            self.selected_spell_face(object)
                .is_some_and(|face| self.pack.split_half_is_instant(face))
        } else {
            self.pack.can_cast_at_instant_speed(definition)
        };
        if choices.web_slinging && !super::web_slinging::can_elect(self, object, meta.player) {
            return rejected(CommandRejection::CannotPay);
        }
        if choices.sneak.is_some() && !super::sneak::can_elect(self, object, meta.player) {
            return rejected(CommandRejection::CannotPay);
        }
        if choices.sneak.is_none()
            && !suspend_cast
            && !madness
            && !instant_speed
            && !super::additional_cost::behold::can_offer_flash(self, meta.player, object)
            && !super::paid_flash::available(self, object, back)
            && !super::emerge::offering::elected(self, object, &choices)
            && !self.sorcery_timing(meta.player)
            && !self.flash_permitted(meta.player, object, selected_back_face)
            && (back || !self.has_target_flash(definition))
        {
            return rejected(CommandRejection::SorceryTiming);
        }
        let subject = if back {
            super::in_flight::InFlightSubject::CastBack(object)
        } else {
            super::in_flight::InFlightSubject::Cast(object)
        };
        if let Some(outcome) = super::teamwork_announcement::begin(self, meta, subject, &choices) {
            return outcome;
        }
        if let Some(outcome) = self.begin_gift(meta, subject, &choices) {
            return outcome;
        }
        if !self.subject_has_variable_cost(subject)
            && !self.additional_costs_have_completion(meta.player, subject, &choices)
        {
            return rejected(CommandRejection::CannotPay);
        }
        // An election made before the targets fixes the form of the spell.
        let modal = !super::casting_branch::elected(self, subject, &mut choices)
            && self
                .ability_for_subject(subject)
                .and_then(vizier_content_magic::AbilityDefinition::announcement_mode_choice)
                .is_some();
        let target_groups = self.legal_target_groups_for_subject_with_choices(subject, &choices);
        if modal {
            if !self.modal_ability_has_completion(subject) {
                return rejected(CommandRejection::NoLegalTargets);
            }
        } else if !target_groups_have_completion(&target_groups) {
            return rejected(CommandRejection::NoLegalTargets);
        }
        if super::casting_form::cost_id(self, subject).is_some()
            || super::spree::has_cost(self, subject)
        {
            return self.suspend_subject_for_modes(meta, subject);
        }
        // An offered cost states X as zero (rule 107.3b), so X is not asked.
        if self.subject_has_variable_cost(subject)
            && choices.collect_evidence().is_none()
            && (super::offered_cost::cost_of(&self.pack, &choices).is_none()
                || super::flashback::variable_election(self, subject).is_some())
        {
            if !self
                .payable_variable_range(meta.player, subject)
                .is_ok_and(|range| range.is_some())
            {
                return rejected(CommandRejection::CannotPay);
            }
            return if modal {
                self.suspend_gift_for_modes(meta, subject, choices.gift)
            } else {
                self.suspend_gift_for_variables(meta, subject, &choices)
            };
        }
        let Some(options) = self.preflight_spell_payment_options(meta.player, subject, &choices)
        else {
            return faulted(EngineFault::UnsupportedManaCost);
        };
        let player = self.player(meta.player).expect("player");
        let spend_kind = self.mana_spend_kind_for_subject(subject);
        let permissions = self.mana_spend_permissions_for_subject(meta.player, subject);
        let pool_can_pay = options.iter().any(|(cost, _, life)| {
            if !self.can_pay_subject_life(meta.player, u64::from(*life), subject) {
                return false;
            }
            spend_mana(
                &player.mana,
                cost,
                &spend_kind,
                &permissions,
                self.unlimited_mana_for(meta.player),
            )
            .is_some()
        });
        // Admission needs one legal payment, not a fully ranked automatic plan.
        // Use the same subject-aware existence query as recipient cast offers.
        if target_groups.is_empty()
            && !self.has_payable_cast_election(meta.player, subject, &choices)
            && !pool_can_pay
            && !options.iter().any(|(cost, _, life)| {
                self.can_pay_subject_life(meta.player, u64::from(*life), subject)
                    && (self.subject_has_plan(meta.player, subject, cost)
                        || self.can_pay_with_special_sources(meta.player, subject, cost)
                        || super::payment::assist::could_pay(self, meta.player, subject, cost))
            })
        {
            return rejected(CommandRejection::CannotPay);
        }
        if modal {
            return self.suspend_gift_for_modes(meta, subject, choices.gift);
        }
        if target_groups.is_empty() {
            return if self.subject_cost_is_free(meta.player, subject, &choices)
                && !choices.web_slinging
                && !self.subject_requires_cost_choice(subject)
                && options.iter().all(|(_, _, life)| *life == 0)
            {
                self.finish_cast_subject(meta, subject, &choices, &[])
            } else {
                self.suspend_subject_for_payment(meta, subject, &choices)
            };
        }
        self.suspend_for_target_with_choices(meta, subject, &target_groups, choices)
    }

    pub(super) fn suspend_spell_resolution_for_targets(
        &mut self,
        meta: MagicCommandMeta,
        stack_object: ObjectId,
        decision_player: PlayerId,
        groups: Vec<PendingTargetGroup>,
        choices: StackChoices,
    ) -> MagicOutcome {
        let in_flight = match super::in_flight::InFlightAction::for_spell_resolution_targets(
            &self.state,
            meta,
            stack_object,
            decision_player,
            groups.clone(),
            choices,
        ) {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
        let pending = PendingTargetDecision {
            id: in_flight.decision,
            player: decision_player,
            authority: self
                .decision_authority(decision_player)
                .expect("validated decision subject"),
            spell: stack_object,
            expected_revision: in_flight.decision_revision,
            groups,
        };
        self.in_flight = Some(in_flight);
        MagicOutcome::Suspended(pending)
    }

    pub(super) fn suspend_resolution_ability_for_targets(
        &mut self,
        meta: MagicCommandMeta,
        stack_object: ObjectId,
        decision_player: PlayerId,
        groups: Vec<PendingTargetGroup>,
        choices: StackChoices,
    ) -> MagicOutcome {
        let in_flight = match super::in_flight::InFlightAction::for_resolution_ability_targets(
            &self.state,
            meta,
            stack_object,
            decision_player,
            groups.clone(),
            choices,
        ) {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
        let pending = PendingTargetDecision {
            id: in_flight.decision,
            player: decision_player,
            authority: self
                .decision_authority(decision_player)
                .expect("validated decision subject"),
            spell: stack_object,
            expected_revision: in_flight.decision_revision,
            groups,
        };
        self.in_flight = Some(in_flight);
        MagicOutcome::Suspended(pending)
    }

    pub(super) fn finish_cast(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        choices: &StackChoices,
    ) -> MagicOutcome {
        self.finish_cast_with_sources(meta, object, choices, &[])
    }

    pub(super) fn finish_cast_with_sources(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        choices: &StackChoices,
        sources: &[ManaAbilityActivation],
    ) -> MagicOutcome {
        let subject = self
            .in_flight
            .as_ref()
            .map_or(super::in_flight::InFlightSubject::Cast(object), |value| {
                value.subject
            });
        self.finish_cast_subject(meta, subject, choices, sources)
    }

    pub(super) fn finish_cast_subject(
        &mut self,
        meta: MagicCommandMeta,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
        sources: &[ManaAbilityActivation],
    ) -> MagicOutcome {
        self.finish_cast_with_sources_preferring_life(meta, subject, choices, sources, false)
    }

    pub(super) fn finish_cast_with_sources_preferring_life(
        &mut self,
        meta: MagicCommandMeta,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
        sources: &[ManaAbilityActivation],
        prefer_life: impl Into<super::phyrexian_payment::LifePayment>,
    ) -> MagicOutcome {
        self.finish_cast_with_payment(meta, subject, choices, sources, prefer_life.into(), None)
    }

    fn check_cast_timing(
        &self,
        subject: super::in_flight::InFlightSubject,
        caster: PlayerId,
        choices: &StackChoices,
    ) -> Result<(), CommandRejection> {
        if !cast_target_restrictions::timing_allows(self, subject, caster, choices) {
            return Err(CommandRejection::SorceryTiming);
        }
        // Casts during resolution can use a different transaction player.
        if !super::spell_casting_prohibition::within_spell_limit(self, caster) {
            return Err(CommandRejection::CastTimingRestriction);
        }
        Ok(())
    }

    pub(super) fn finish_cast_with_payment(
        &mut self,
        meta: MagicCommandMeta,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
        sources: &[ManaAbilityActivation],
        prefer_life: super::phyrexian_payment::LifePayment,
        selection: Option<&super::PaymentSelection>,
    ) -> MagicOutcome {
        let object = subject.object();
        let caster = super::cast_method::controller(self, object, meta.player);
        if let Err(reason) = self.check_cast_timing(subject, caster, choices) {
            return rejected(reason);
        }
        let (transaction_meta, _) = super::delayed_free_cast::cast_meta(self, subject, meta);
        let suspend_stack = super::delayed_free_cast::cast_context(self, object, caster);
        let controlled_play_context = super::controlled_play::instruction_context(self, object);
        let resolving_cast = suspend_stack.is_some()
            || super::resolution_evaluation::draw_cast::cast_context(self, object, caster)
                .is_some();
        let retain_cast_face = self.retain_cast_context(object, resolving_cast);
        // Only the payment cursor records the waterbend of a chosen form, and
        // the helpers of that form need it until the payment is selected.
        let helpers_need_cursor = super::payment::waterbend::casting_cost(self, subject).is_some();
        let declined = super::offered_cost::declined(self, object);
        let in_flight = if retain_cast_face || helpers_need_cursor || declined {
            self.in_flight.clone()
        } else {
            self.in_flight.take()
        };
        // Target and payment resume handlers validate the complete fence before
        // reaching this finalizer. Repeating it here would hash unchanged state.
        if let Some(value) = &in_flight
            && (!super::command::same_transaction(value.meta, transaction_meta)
                || value.subject != subject)
        {
            self.in_flight = in_flight;
            return rejected(CommandRejection::InvalidInFlightCast);
        }
        let cast_mana::CastManaPreparation {
            before: before_mana,
            kept: kept_mana,
            payable: payable_mana,
            sources: mut source_plan,
            permissions,
            assignments,
            ordered_assist,
        } = match self.prepare_cast_mana(
            transaction_meta,
            caster,
            subject,
            in_flight.as_ref(),
            sources,
            selection,
        ) {
            Ok(prepared) => prepared,
            Err(refusal) => {
                self.in_flight = in_flight;
                return refusal.outcome();
            }
        };
        let Some((requirements, static_modifiers, life, mut payment)) = self.select_spell_payment(
            subject,
            choices,
            caster,
            (&payable_mana, &permissions, &assignments),
            prefer_life,
            in_flight.as_ref().and_then(|c| c.assist.as_ref()),
        ) else {
            self.in_flight = in_flight;
            return rejected(CommandRejection::CannotPay);
        };
        let convokers = if self.pack.records_convokers() {
            super::payment::convoke::convokers(&payment.record)
        } else {
            Vec::new()
        };
        if !super::payment::assist::finalize(
            self,
            in_flight.as_ref(),
            &mut source_plan,
            &mut payment,
            &requirements,
            (transaction_meta, subject),
            ordered_assist,
        ) {
            self.in_flight = in_flight;
            return rejected(CommandRejection::CannotPay);
        }
        if helpers_need_cursor && !retain_cast_face && !declined {
            self.in_flight = None;
        }
        let (mut locked_choices, additional_random_discards) = match self.plan_cast_object_costs(
            transaction_meta,
            caster,
            subject,
            choices,
            life,
            &mut source_plan,
        ) {
            Ok(planned) => planned,
            Err(refusal) => {
                self.in_flight = in_flight;
                return refusal.outcome();
            }
        };
        let Some(reveals) = self.lock_cast_reveals(caster, subject, &mut locked_choices) else {
            self.in_flight = in_flight;
            return rejected(CommandRejection::IllegalPaymentDecision);
        };
        let old_location = self
            .state
            .objects()
            .get(object)
            .expect("validated object")
            .location;
        // Count the elected parts after expansion. The printed ability can
        // wrap an evidence payment in an optional cost (rules 601.2b, 701.59).
        let (additional_cost_count, evidence_count) = self
            .additional_costs_for_subject(subject, choices)
            .map_or((0, 0), |costs| cast_cost_counts(&costs));
        let Some(locked_cost) = self.locked_cast_cost(
            subject,
            choices,
            requirements,
            additional_cost_count,
            static_modifiers,
        ) else {
            self.in_flight = in_flight;
            return faulted(EngineFault::UnsupportedManaCost);
        };

        if declined && !retain_cast_face {
            self.in_flight = None;
        }
        if let Err(error) = self.retain_paid_mana_sources(&mut payment.record, &source_plan) {
            self.in_flight = in_flight;
            return faulted(error);
        }
        self.settle_offered_price(&mut locked_choices);
        let spell_program = self.spell_program_for_cast_subject(subject, &locked_choices);
        self.strip_adventure_cast_face_mode(object, &mut locked_choices);
        super::bestow::strip_form_mode(self, object, &mut locked_choices);
        let cast_via = self.elected_cast_method(
            subject,
            caster,
            &locked_choices,
            suspend_stack,
            !resolving_cast && !declined,
        );
        locked_choices.waiver_declined |= declined;
        locked_choices.set_main_phase_caster(super::addendum::capture(self, caster, spell_program));
        locked_choices.held_as_cast =
            match super::held_as_cast::capture(self, caster, subject, &source_plan) {
                Ok(held) => held,
                Err(error) => {
                    self.in_flight = in_flight;
                    return faulted(error);
                }
            };
        let spell = crate::state::SpellState {
            controller: caster,
            cast_from: old_location,
            cast_via,
            program: spell_program,
            choices: locked_choices,
            cost: locked_cost,
            payment: payment.record,
            cast_event: self.state.next_event,
        };
        let spell_request =
            match self.paid_spell_request(subject, caster, in_flight.as_ref(), &convokers, spell) {
                Ok(request) => request,
                Err(outcome) => {
                    self.in_flight = in_flight;
                    return *outcome;
                }
            };
        super::prepared::push_cast(
            self.rules_query(),
            object,
            spell_request,
            &mut source_plan.mutations,
            &mut source_plan.zone_change_batches,
        );
        // Source costs prepared in order may move a producer before spending.
        // Cast preparation then rebinds both pools to the retained incarnation.
        source_plan.mutations.push(MagicEventKind::ManaChanged {
            game: self.state.active_game_id(),
            player: caster,
            before: before_mana,
            after: kept_mana.into_iter().chain(payment.remaining).collect(),
        });
        let mut prepared = match super::controlled_play::prepare_cast(
            self,
            object,
            caster,
            controlled_play_context,
            source_plan,
        ) {
            Ok(value) => value,
            Err(error) => {
                self.in_flight = in_flight;
                return faulted(error);
            }
        };
        let collected = evidence_count + usize::from(choices.collect_evidence().is_some());
        if let Err(error) = finish_plan(self, object, caster, &mut prepared, collected) {
            self.in_flight = in_flight;
            return faulted(error);
        }
        prepared.plan.ordered_draws.extend(
            reveals
                .into_iter()
                .map(super::command::InitialMutation::Reveal),
        );
        super::madness::augment_cast_plan(self, object, caster, &mut prepared.plan);
        super::miracle::augment_cast_plan(self, object, caster, &mut prepared.plan);
        prepared
            .plan
            .random_discards
            .extend(additional_random_discards);
        Self::move_spell_before_random_discard(&mut prepared.plan, object);
        if let Some(outcome) =
            super::resolution_evaluation::draw_cast::finish_cast(self, transaction_meta, &prepared)
        {
            return outcome;
        }
        self.finish_prepared_paid_cast(transaction_meta, prepared, in_flight, retain_cast_face)
    }

    /// An elected offer of a stated price becomes the keyword that it pays.
    fn settle_offered_price(&self, locked_choices: &mut StackChoices) {
        // The offer identifies the particular instance until the cost is
        // locked. The stack records just the keyword paid (rule 118.9a).
        if let Some(price) = locked_choices
            .offered
            .and_then(|ability| super::combat_cost_grant::stated(&self.pack, ability))
        {
            locked_choices.offered = None;
            price.elect(locked_choices);
        }
    }

    /// The cast method that the paid spell keeps on the stack.
    fn elected_cast_method(
        &self,
        subject: super::in_flight::InFlightSubject,
        caster: PlayerId,
        locked_choices: &StackChoices,
        suspend_stack: Option<ObjectId>,
        allow_bottom: bool,
    ) -> crate::state::CastMethod {
        let object = subject.object();
        let cast_via = super::disturb::cast_method(self, subject, caster)
            .or_else(|| super::converted_cast::cast_method(self, subject, caster))
            .unwrap_or_else(|| super::cast_method::select(self, object, caster, suspend_stack));
        self.paid_cast_method(subject, caster, locked_choices, allow_bottom, cast_via)
    }

    /// The request that moves the paid spell to the stack, with its admissions.
    fn paid_spell_request(
        &self,
        subject: super::in_flight::InFlightSubject,
        caster: PlayerId,
        in_flight: Option<&super::in_flight::InFlightAction>,
        convokers: &[crate::state::ObjectReference],
        spell: crate::state::SpellState,
    ) -> Result<crate::state::ZoneChangeRequest, Box<MagicOutcome>> {
        let Some(mut spell_request) =
            super::actions_cast_request::request(self, subject, in_flight, spell)
        else {
            return Err(Box::new(faulted(EngineFault::SpellDefinition)));
        };
        spell_request
            .entering_designations
            .extend(super::casting_mana::convoke_records(&self.state, convokers));
        if !super::graveyard_spell_permission::bind_paid_request(self, &mut spell_request) {
            return Err(Box::new(rejected(CommandRejection::InvalidInFlightCast)));
        }
        if let Some(outcome) = self.bounded_spell_request_refusal(caster, &spell_request) {
            return Err(Box::new(outcome));
        }
        Ok(spell_request)
    }

    fn move_spell_before_random_discard(plan: &mut super::command::BoundaryPlan, object: ObjectId) {
        // The spell leaves the hand before a random cost selects from it
        // (rule 601.2a).
        if !plan.random_discards.is_empty()
            && let Some(spell) = plan
                .zone_change_batches
                .iter()
                .position(|batch| batch.iter().any(|request| request.object == object))
        {
            let batch = plan.zone_change_batches.remove(spell);
            plan.before_zone_change_batches.push(batch);
        }
    }

    #[inline(never)]
    fn plan_cast_object_costs(
        &self,
        meta: MagicCommandMeta,
        caster: PlayerId,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
        life: u32,
        source_plan: &mut super::payment::ManaSourcePaymentPlan,
    ) -> Result<
        (
            StackChoices,
            Vec<super::random_discard::RandomDiscardInstruction>,
        ),
        super::mana_ability_activation::Refusal,
    > {
        use super::mana_ability_activation::Refusal;
        const CANNOT_PAY: Refusal = Refusal::Rejected(CommandRejection::CannotPay);
        if !super::web_slinging::validate_return(self, meta, caster, subject, choices, source_plan)
            .map_err(Refusal::Faulted)?
        {
            return Err(CANNOT_PAY);
        }
        let mut extra = self
            .additional_cost_plan(
                caster,
                subject,
                choices,
                source_plan.zone_change_batches.iter().map(Vec::len).sum(),
                &source_plan.mutations,
            )
            .ok_or(CANNOT_PAY)?;
        source_plan.mutations.extend(extra.mutations);
        if !self.append_cast_life_payment(caster, life, &mut source_plan.mutations) {
            return Err(CANNOT_PAY);
        }
        // The card of the spell takes the record, and the spell keeps it.
        if let Some(host) =
            super::exile_record::reading_card(&self.state, self.pack.catalog(), subject.object())
        {
            let costs = extra.zone_change_batches.iter_mut().flatten();
            super::exile_record::mark(&self.state, costs, host);
        }
        source_plan
            .zone_change_batches
            .extend(extra.zone_change_batches);
        Ok((extra.locked_choices, extra.random_discards))
    }

    fn append_cast_life_payment(
        &self,
        caster: PlayerId,
        life: u32,
        mutations: &mut Vec<MagicEventKind>,
    ) -> bool {
        if life == 0 {
            return true;
        }
        if !super::life_paid_mana::can_pay_life(self.rules_query(), caster, u64::from(life)) {
            return false;
        }
        let Some(payment) = super::additional_cost::life_payment_mutation(
            self.player(caster).expect("player").life,
            self.state.active_game_id(),
            caster,
            mutations,
            life,
        ) else {
            return false;
        };
        mutations.push(payment);
        true
    }

    fn finish_prepared_paid_cast(
        &mut self,
        transaction_meta: MagicCommandMeta,
        prepared: super::controlled_play::PreparedCast,
        in_flight: Option<super::in_flight::InFlightAction>,
        retain_cast_face: bool,
    ) -> MagicOutcome {
        super::mana_damage::retain_cursor(
            self,
            &prepared.plan.mana_activations,
            in_flight.as_ref(),
        );
        if retain_cast_face {
            self.in_flight = None;
        }
        let before_cast = self.state.revision();
        let outcome = self.commit_prepared_cast(transaction_meta, prepared);
        // A committed cast can yield a trigger's announcement choice. The
        // revision change confirms that the new cursor owns the next decision.
        if self.state.revision() == before_cast && !outcome.accepted_boundary() {
            self.in_flight = in_flight;
        }
        outcome
    }

    fn retain_cast_context(&self, object: ObjectId, delayed_free_cast: bool) -> bool {
        self.retain_cast_face_selection(object)
            || delayed_free_cast
            || super::resolution_evaluation::discover_evaluation(self).is_some()
    }

    fn paid_cast_method(
        &self,
        subject: super::in_flight::InFlightSubject,
        caster: PlayerId,
        choices: &StackChoices,
        allow_bottom: bool,
        cast_via: crate::state::CastMethod,
    ) -> crate::state::CastMethod {
        let object = subject.object();
        let cast_via = if allow_bottom
            && cast_via == crate::state::CastMethod::Normal
            && !self.state.effects().is_empty()
            && super::play_grant::bottom_grant(
                self,
                caster,
                object,
                matches!(subject, super::in_flight::InFlightSubject::CastBack(_)),
            ) {
            crate::state::CastMethod::Alternative(super::cast_method::OFFER_BOTTOM_CAST)
        } else {
            cast_via
        };
        // A paid offer can also have a price election. The locked choices
        // retain that payment, while this marker belongs to the spell.
        if matches!(
            cast_via,
            crate::state::CastMethod::Alternative(
                super::cast_method::OFFER_BOTTOM_CAST | super::cast_method::FILTERED_EXILE_CAST
            )
        ) {
            cast_via
        } else {
            self.selected_alternative_cast_method(subject, choices, cast_via)
        }
    }

    fn selected_alternative_cast_method(
        &self,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
        ordinary: crate::state::CastMethod,
    ) -> crate::state::CastMethod {
        let object = subject.object();
        if choices.collect_evidence().is_some() {
            crate::state::CastMethod::Alternative(super::collect_evidence_cast::CAST_TAG)
        } else if choices.offered.is_some()
            && self.owner(object).is_some_and(|owner| {
                super::escape::elected(self, subject, owner, choices).is_some()
            })
        {
            crate::state::CastMethod::Alternative(super::escape::ESCAPE_CAST)
        } else if choices.offered.is_some()
            && self.owner(object).is_some_and(|owner| {
                super::flashback::elected(self, subject, owner, choices).is_some()
            })
        {
            crate::state::CastMethod::Alternative(super::flashback::FLASHBACK_CAST)
        } else if super::offered_cost::cost_of(&self.pack, choices).is_some() {
            crate::state::CastMethod::Alternative(super::offered_cost::CAST_TAG)
        } else if super::mutate::selected(self, object, choices) {
            crate::state::CastMethod::Alternative(super::mutate::MUTATE_CAST)
        } else if choices.blitzed == crate::state::BlitzCost::Paid {
            crate::state::CastMethod::Alternative(super::blitz::BLITZ_CAST)
        } else if choices.prowl == crate::state::ProwlCost::Paid {
            crate::state::CastMethod::Alternative(super::prowl::RULE)
        } else if choices.freerunning == crate::state::FreerunningCost::Paid {
            crate::state::CastMethod::Alternative(super::freerunning::RULE)
        } else if choices.spectacle == crate::state::SpectacleCost::Paid {
            crate::state::CastMethod::Alternative(super::spectacle::RULE)
        } else if choices.dashed == crate::state::DashCost::Paid {
            crate::state::CastMethod::Alternative(super::dash::DASH_CAST)
        } else if choices.warped == crate::state::WarpCost::Paid {
            crate::state::CastMethod::Alternative(super::warp::WARP_CAST)
        } else if super::casting_form::selected_cost(self, subject, choices).is_some() {
            crate::state::CastMethod::Alternative(super::casting_form::provenance(self, subject))
        } else if choices.sneak.is_some() {
            crate::state::CastMethod::Alternative(super::sneak::SNEAK_CAST)
        } else if choices.emerged.is_paid() && !super::emerge::offering::is_offering(self, object) {
            crate::state::CastMethod::Alternative(super::emerge::EMERGE_CAST)
        } else if choices.web_slinging {
            crate::state::CastMethod::Alternative(super::web_slinging::RULE)
        } else if choices.surged.is_paid() {
            crate::state::CastMethod::Alternative(super::surge::rule(self, object))
        } else if choices.evoked {
            crate::state::CastMethod::Alternative(super::evoke::EVOKE_CAST)
        } else {
            ordinary
        }
    }

    fn commit_prepared_cast(
        &mut self,
        meta: MagicCommandMeta,
        prepared: super::controlled_play::PreparedCast,
    ) -> MagicOutcome {
        if let Some((object, evaluation)) = prepared.resume_discover {
            return super::resolution_evaluation::resume_discover_cast(
                self,
                meta,
                object,
                evaluation,
                prepared.plan,
            );
        }
        if prepared.state_based {
            self.commit_with_state_based_plan(
                meta,
                prepared.source,
                prepared.plan,
                prepared.priority_holder,
            )
        } else {
            self.commit_plan(meta, prepared.source, prepared.plan)
        }
    }

    #[inline(never)]
    fn locked_cast_cost(
        &self,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
        requirements: Vec<crate::state::ManaRequirement>,
        additional_cost_count: usize,
        static_modifiers: super::cost_increase::AppliedStaticCostModifiers,
    ) -> Option<LockedCost> {
        let mut cost = LockedCost::spell(requirements, additional_cost_count);
        cost.chosen_variables = choices.variables.clone();
        super::compleated::record(&mut cost, static_modifiers.phyrexian_life_symbols);
        let target_increase = self.target_count_cost_increase_amount(subject, choices)?;
        if target_increase > CheckedI64::ZERO {
            cost.increases.push(CostAdjustment {
                source: RulesSource::Object(ObjectReference::Live(subject.object())),
                amount: target_increase,
            });
        }
        if !cost.increases.is_empty() || !static_modifiers.increases.is_empty() {
            cost.calculation_order.push(CostStage::Increase);
        }
        static_modifiers.record_in(&mut cost);
        Some(cost)
    }

    pub(in crate::game) fn cast_request_face(
        &self,
        subject: super::in_flight::InFlightSubject,
        in_flight: Option<&super::in_flight::InFlightAction>,
        request: ZoneChangeRequest,
    ) -> Option<ZoneChangeRequest> {
        let object = subject.object();
        let definition = self.card_definition(object)?;
        if matches!(subject, super::in_flight::InFlightSubject::CastBack(_)) {
            let face = self.pack.cast_back_face(definition)?;
            return Some(if self.pack.modal_back_face(definition).is_some() {
                request.with_modal_face(face)
            } else {
                request.with_face(face)
            });
        }
        if self.pack.split_halves(definition).is_some() {
            return Some(request.with_split_face(in_flight?.cast_face?));
        }
        if self.chose_adventure_face(object) {
            let face = super::adventure_layout::spell_face(&self.pack, definition)?;
            return Some(request.with_face(face));
        }
        Some(request)
    }

    pub(super) fn zone_batch(
        &self,
        requests: &[ZoneChangeRequest],
    ) -> Result<crate::state::ZoneChangeBatch, crate::state::ZoneChangeError> {
        let requests = super::aftermath::replace_stack_departures_cow(
            &self.state,
            &self.pack,
            std::borrow::Cow::Borrowed(requests),
        );
        propose_zone_changes(
            &self.state,
            &ZoneChangeContext {
                catalog: self.pack.catalog(),
                characteristic_rules: &self.characteristic_rules,
            },
            &requests,
        )
    }

    /// Moves the witnesses of a construction. The graph states where each
    /// object stands, so no replacement effect of the rebuilt state may move
    /// it elsewhere (a card in a graveyard beside Rest in Peace stays there).
    pub(super) fn construction_batch(
        &self,
        requests: &[ZoneChangeRequest],
    ) -> Result<crate::state::ZoneChangeBatch, crate::state::ZoneChangeError> {
        crate::state::record_zone_changes(
            &self.state,
            &ZoneChangeContext {
                catalog: self.pack.catalog(),
                characteristic_rules: &self.characteristic_rules,
            },
            requests,
        )
    }

    #[cfg(test)]
    pub(super) fn legal_target_groups(&self, object: ObjectId) -> Vec<PendingTargetGroup> {
        self.legal_target_groups_for_subject(super::in_flight::InFlightSubject::Cast(object))
    }

    pub(super) fn legal_target_groups_for_subject(
        &self,
        subject: super::in_flight::InFlightSubject,
    ) -> Vec<PendingTargetGroup> {
        let choices = self.in_flight.as_ref().and_then(|in_flight| {
            (in_flight.subject == subject)
                .then_some(&in_flight.stage)
                .and_then(|stage| match stage {
                    super::in_flight::InFlightStage::Variables { choices, .. }
                    | super::in_flight::InFlightStage::Targets { choices, .. }
                    | super::in_flight::InFlightStage::Payment(choices) => Some(choices),
                    super::in_flight::InFlightStage::ValueChoice { .. }
                    | super::in_flight::InFlightStage::CoinFlipDecision { .. }
                    | super::in_flight::InFlightStage::Modes { .. }
                    | super::in_flight::InFlightStage::EntryValues(_)
                    | super::in_flight::InFlightStage::ObjectChoice { .. }
                    | super::in_flight::InFlightStage::PlayerChoice { .. }
                    | super::in_flight::InFlightStage::TapStateChoice { .. }
                    | super::in_flight::InFlightStage::TextWordChoice { .. }
                    | super::in_flight::InFlightStage::ManaAbilityChoice { .. }
                    | super::in_flight::InFlightStage::DamageOrder { .. }
                    | super::in_flight::InFlightStage::ReplacementChoice { .. }
                    | super::in_flight::InFlightStage::ObjectGroupChoice { .. }
                    | super::in_flight::InFlightStage::ProliferateChoice { .. }
                    | super::in_flight::InFlightStage::VentureChoice { .. }
                    | super::in_flight::InFlightStage::TriggerOrder { .. }
                    | super::in_flight::InFlightStage::ComponentChoice { .. }
                    | super::in_flight::InFlightStage::DiscardPlacementChoice { .. } => None,
                })
        });
        choices.map_or_else(
            || self.legal_target_groups_for_subject_with_variables(subject, None),
            |choices| self.legal_target_groups_for_subject_with_choices(subject, choices),
        )
    }

    pub(super) fn legal_target_groups_for_subject_with_choices(
        &self,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
    ) -> Vec<PendingTargetGroup> {
        self.legal_target_groups_for_subject_with_bindings(
            subject,
            (!choices.variables.is_empty()).then_some(&choices.variables),
            Some(&choices.modes),
            Some(choices),
        )
    }

    pub(super) fn legal_target_groups_for_subject_with_variables(
        &self,
        subject: super::in_flight::InFlightSubject,
        variables: Option<
            &std::collections::BTreeMap<crate::state::VariableId, crate::state::GameInt>,
        >,
    ) -> Vec<PendingTargetGroup> {
        self.legal_target_groups_for_subject_with_bindings(subject, variables, None, None)
    }

    fn legal_target_groups_for_subject_with_bindings(
        &self,
        subject: super::in_flight::InFlightSubject,
        variables: Option<
            &std::collections::BTreeMap<crate::state::VariableId, crate::state::GameInt>,
        >,
        modes: Option<&[crate::state::ModeId]>,
        choices: Option<&StackChoices>,
    ) -> Vec<PendingTargetGroup> {
        if matches!(subject, super::in_flight::InFlightSubject::Cast(_))
            && let Some(groups) = super::mutate::target_groups(self, subject.object(), choices)
        {
            return groups;
        }
        let Some(ability) = self.ability_for_subject(subject) else {
            return Vec::new();
        };
        let object = subject.object();
        let Some(source_controller) = super::delayed_free_cast::casting_player(self, subject)
            .or_else(|| self.controller(object))
            .or_else(|| {
                // A card to be cast has no controller. "You" is its caster,
                // who need not own it (rules 109.5 and 112.2).
                self.priority_holder()
                    .filter(|_| {
                        matches!(
                            subject,
                            super::in_flight::InFlightSubject::Cast(_)
                                | super::in_flight::InFlightSubject::CastBack(_)
                        )
                    })
                    .map(|player| super::cast_method::controller(self, object, player))
            })
            .or_else(|| self.owner(object))
        else {
            return Vec::new();
        };
        let stack_ability = match subject {
            super::in_flight::InFlightSubject::ResolutionAbility(object) => self
                .rules_query()
                .resolution_object(object)
                .and_then(|object| match &object.role {
                    ObjectRole::StackAbility(ability) => Some(ability),
                    _ => None,
                }),
            _ => None,
        };
        let source = stack_ability.map_or(ObjectReference::Live(object), |ability| {
            ability.source.clone()
        });
        let groups = self.legal_target_groups_for_ability(
            ability,
            source_controller,
            &source,
            TargetOfferBindings {
                observation: stack_ability.map_or_else(Default::default, |stack| {
                    super::query::TargetObservation::for_ability(
                        ability,
                        &stack.captured,
                        self.into(),
                    )
                }),
                variables,
                modes,
                choices,
                source_colors: None,
            },
        );
        let mut groups = choices.map_or_else(
            || groups.clone(),
            |choices| super::splice::target_groups(self, subject, choices, groups.clone()),
        );
        cast_target_restrictions::filter(self, subject, source_controller, &mut groups);
        // An ability on the stack cannot target itself (rule 115.5).
        if matches!(
            subject,
            super::in_flight::InFlightSubject::ResolutionAbility(_)
        ) {
            for group in &mut groups {
                group
                    .legal_targets
                    .retain(|candidate| *candidate != Target::Object(object));
            }
        }
        let counter_distribution = choices
            .filter(|_| {
                ability
                    .traits
                    .contains(&vizier_content_magic::AbilityTrait::DistributesChosenXAmongTargets)
            })
            .and_then(|choices| {
                let (group, total, _) =
                    self.announced_division_contract(subject, choices).ok()??;
                Some((group, u32::try_from(total).ok()?))
            });
        for group in &mut groups {
            if let Some((occurrence, maximum)) = counter_distribution
                && u64::from(group.id) == occurrence.0
            {
                group.maximum = group.maximum.min(maximum);
            }
            super::target_selection::restrict_offer_to_partitions(group);
        }
        groups
    }

    pub(super) fn is_pending_trigger_target(
        &self,
        subject: super::in_flight::InFlightSubject,
    ) -> bool {
        let super::in_flight::InFlightSubject::ResolutionAbility(object) = subject else {
            return false;
        };
        if super::trigger_placement::is_pending_target(&self.state, &self.pack, object) {
            return true;
        }
        let Some(choices) = self.in_flight.as_ref().and_then(|in_flight| {
            (in_flight.subject == subject).then_some(match &in_flight.stage {
                super::in_flight::InFlightStage::Targets { choices, .. } => Some(choices),
                _ => None,
            })?
        }) else {
            return false;
        };
        let Some(ObjectRole::StackAbility(ability)) =
            self.state.objects().get(object).map(|value| &value.role)
        else {
            return false;
        };
        matches!(
            ability.kind,
            crate::state::StackAbilityKind::Triggered { .. }
                | crate::state::StackAbilityKind::ReflexiveTriggered { .. }
        ) && ability.choices.target_groups.is_empty()
            && self
                .pack
                .catalog()
                .ability(ability.definition)
                .is_some_and(|definition| {
                    definition.trigger.is_some()
                        && super::triggers::selected_mode_targets(definition, choices)
                            .is_some_and(|targets| !targets.is_empty())
                })
    }

    pub(super) fn subject_target_groups_have_completion(
        &self,
        subject: super::in_flight::InFlightSubject,
    ) -> bool {
        if self.in_flight.is_none()
            && matches!(
                subject,
                super::in_flight::InFlightSubject::Cast(_)
                    | super::in_flight::InFlightSubject::CastBack(_)
                    | super::in_flight::InFlightSubject::ActivatedAbility(_)
            )
            && !(matches!(subject, super::in_flight::InFlightSubject::Cast(obj)
                if super::mutate::definition(self.rules_query(), obj).is_some()))
            && !matches!(
                subject,
                super::in_flight::InFlightSubject::Cast(obj)
                    | super::in_flight::InFlightSubject::CastBack(obj)
                    if self.card_definition(obj).and_then(|id| self.pack.get(id)).is_some_and(|card| {
                        use vizier_content_magic::CardCastingRestriction as Restriction;
                        let rules = &card.casting_restrictions;
                        rules.contains(&Restriction::NoUntappedPermanentTargets)
                            || rules.contains(&Restriction::NoUntappedCreatureTargets)
                            || rules.contains(&Restriction::FlashIfTargetsControlledPermanent)
                    })
            )
            && let Some(ability) = self.ability_for_subject(subject)
        {
            if ability.targets.is_empty() && ability.announcement_mode_choice().is_none() {
                if crate::state::verifying_memos() {
                    assert!(
                        target_groups_have_completion(
                            &self.legal_target_groups_for_subject(subject)
                        ),
                        "empty target group fast path disagreed with full target enumeration"
                    );
                }
                return true;
            }
            let object = subject.object();
            if let Some(source_controller) = super::delayed_free_cast::casting_player(self, subject)
                .or_else(|| self.controller(object))
                .or_else(|| self.owner(object))
                && let Some(fast) = self.rules_query().simple_single_group_has_legal_target(
                    ability,
                    source_controller,
                    &ObjectReference::Live(object),
                )
            {
                if crate::state::verifying_memos() {
                    let expected = target_groups_have_completion(
                        &self.legal_target_groups_for_subject(subject),
                    );
                    assert_eq!(
                        fast, expected,
                        "short-circuit target completion disagreed with full target enumeration"
                    );
                }
                return fast;
            }
        }
        target_groups_have_completion(&self.legal_target_groups_for_subject(subject))
    }

    pub(super) fn legal_target_groups_for_ability(
        &self,
        ability: &vizier_content_magic::AbilityDefinition,
        source_controller: PlayerId,
        source: &ObjectReference,
        bindings: TargetOfferBindings<'_>,
    ) -> Vec<PendingTargetGroup> {
        self.rules_query().legal_target_groups_for_ability(
            ability,
            source_controller,
            source,
            bindings,
        )
    }

    pub(super) fn modal_ability_has_completion(
        &self,
        subject: super::in_flight::InFlightSubject,
    ) -> bool {
        self.modal_ability_has_completion_with_choices(subject, &StackChoices::default())
    }

    pub(super) fn modal_ability_has_completion_with_choices(
        &self,
        subject: super::in_flight::InFlightSubject,
        retained: &StackChoices,
    ) -> bool {
        let Some(choice) = self
            .ability_for_subject(subject)
            .and_then(|ability| ability.mode_choice.as_ref())
        else {
            return true;
        };
        let completing = self.completing_modes(subject, retained).len();
        // A raised minimum holds for the player who announces (rule 603.3c).
        let minimum = self
            .controller(subject.object())
            .filter(|_| choice.maximum_condition.is_some())
            .map_or(u32::from(choice.minimum), |player| {
                self.casting_mode_bounds(choice, subject, player).0
            });
        if choice.allow_repetition {
            minimum == 0 || completing > 0
        } else {
            u32::try_from(completing).is_ok_and(|completing| completing >= minimum)
        }
    }

    /// The offered modes whose targets can all be chosen, in printed order.
    pub(super) fn completing_modes(
        &self,
        subject: super::in_flight::InFlightSubject,
        retained: &StackChoices,
    ) -> Vec<crate::state::ModeId> {
        let Some(ability) = self.ability_for_subject(subject) else {
            return Vec::new();
        };
        let Some(choice) = ability.mode_choice.as_ref() else {
            return Vec::new();
        };
        let offered = self.offered_modes(subject, ability);
        choice
            .modes
            .iter()
            .map(|mode| crate::state::ModeId(mode.ordinal))
            .filter(|mode| offered.contains(mode))
            .filter(|mode| {
                let mut choices = retained.clone();
                choices.modes.clear();
                choices.modes.push(*mode);
                target_groups_have_completion(
                    &self.legal_target_groups_for_subject_with_choices(subject, &choices),
                )
            })
            .collect()
    }

    pub(super) fn ability_for_subject(
        &self,
        subject: super::in_flight::InFlightSubject,
    ) -> Option<&vizier_content_magic::AbilityDefinition> {
        match subject {
            super::in_flight::InFlightSubject::Cast(object) => self.spell_ability(object),
            super::in_flight::InFlightSubject::CastBack(object) => self
                .card_definition(object)
                .and_then(|definition| self.pack.cast_back_face(definition))
                .and_then(|face| self.pack.spell_ability_of_face(face)),
            super::in_flight::InFlightSubject::ActivatedAbility(activation) => self
                .effective_activated_ability_definition(
                    activation.source,
                    activation.ability_ordinal,
                ),
            super::in_flight::InFlightSubject::ResolutionAbility(object) => self
                .rules_query()
                .resolution_object(object)
                .and_then(|object| match &object.role {
                    ObjectRole::StackAbility(ability) => {
                        self.pack.catalog().ability(ability.definition)
                    }
                    _ => None,
                }),
            super::in_flight::InFlightSubject::ResolutionSpell(object) => {
                self.spell_ability(object)
            }
            super::in_flight::InFlightSubject::SpecialAction(_)
            | super::in_flight::InFlightSubject::PlayLand(_)
            | super::in_flight::InFlightSubject::TurnUntap(_)
            | super::in_flight::InFlightSubject::CombatDamage
            | super::in_flight::InFlightSubject::CombatDamageAssignment
            | super::in_flight::InFlightSubject::CombatDeclaration
            | super::in_flight::InFlightSubject::TriggerPlacement(_)
            | super::in_flight::InFlightSubject::ReturnEntry(_)
            | super::in_flight::InFlightSubject::TurnBoundary
            | super::in_flight::InFlightSubject::OpeningHand => None,
        }
    }

    /// The announced distribution total used by native validation and `PlayerView`.
    pub(super) fn target_division_total(
        &self,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
    ) -> Option<(u32, i64)> {
        let (group, total, allow_empty) =
            self.announced_division_contract(subject, choices).ok()??;
        if total < 0 || (total == 0 && allow_empty) {
            return None;
        }
        Some((u32::try_from(group.0).ok()?, total))
    }

    pub(super) fn reset_priority_mutation(&self, holder: PlayerId) -> MagicEventKind {
        let flow = self.active_flow_id();
        MagicEventKind::PriorityChanged {
            game: self.state.active_game_id(),
            flow,
            before: self.active_flow().priority.clone(),
            after: PriorityState::Window {
                holder,
                started_with: holder,
                passed: Vec::new(),
                revision: StateRevision(self.state.revision.0 + 1),
            },
        }
    }

    pub(in crate::game) fn object_in_player_region(
        &self,
        object: ObjectId,
        kind: ZoneKind,
        player: PlayerId,
    ) -> bool {
        self.state
            .active_object(object)
            .is_some_and(|value| value.location == self.location(kind, Some(player)))
            && self.owner(object) == Some(player)
    }

    pub(super) fn can_play_card_from_hand_or_exile(
        &self,
        object: ObjectId,
        player: PlayerId,
    ) -> bool {
        self.object_in_player_region(object, ZoneKind::Hand, player)
            || super::blitz::graveyard_allowed(self, object, player)
            || super::mayhem::can_play(self, object, player)
            || super::warp::graveyard_allowed(self, object, player)
            || super::exile_play_permission::allows(self, player, object)
    }

    fn can_cast_face_from_hand_or_exile(
        &self,
        object: ObjectId,
        player: PlayerId,
        back: bool,
    ) -> bool {
        self.object_in_player_region(object, ZoneKind::Hand, player)
            || super::blitz::graveyard_allowed(self, object, player)
            || super::mayhem::can_play(self, object, player)
            || super::warp::graveyard_allowed(self, object, player)
            || super::exile_play_permission::allows_face(self, player, object, back)
    }

    pub(super) fn creatures(&self) -> Vec<ObjectId> {
        self.objects_in(self.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .filter(|object| self.is_current_creature(*object))
            .collect()
    }

    pub(super) fn is_current_creature(&self, object: ObjectId) -> bool {
        self.pack.creature_type().is_some_and(|creature| {
            self.current_characteristics_shared(object)
                .is_ok_and(|current| current.type_line.card_types.contains(&creature))
        })
    }

    #[inline]
    pub(super) fn stack_objects(&self) -> &[ObjectId] {
        let context = self
            .state
            .active_flow_context()
            .expect("active flow invariant");
        let location = context
            .location(ZoneKind::Stack, None)
            .expect("required region invariant");
        context
            .objects_in(location)
            .expect("region and container invariant")
    }

    #[inline]
    pub(super) fn active_player(&self) -> Option<PlayerId> {
        self.active_flow().turn.player.active()
    }

    /// First priority recipient for this turn, including a departed active
    /// player's retained place in the multiplayer ring (CR 800.4j).
    pub(super) fn priority_starter(&self) -> PlayerId {
        self.rules_query().priority_starter()
    }

    #[inline]
    pub(super) fn priority_holder(&self) -> Option<PlayerId> {
        match self.active_flow().priority {
            PriorityState::Window { holder, .. } => Some(holder),
            PriorityState::Unavailable | PriorityState::TriggerPlacement { .. } => None,
        }
    }
}

#[path = "actions_helpers.rs"]
mod helpers;
/// Count payment groups and evidence requirements in the expanded cost.
/// A counter removal shares the other costs' groups unless paid alone.
fn cast_cost_counts(costs: &[vizier_content_magic::AdditionalCostDefinition]) -> (usize, usize) {
    use vizier_content_magic::AdditionalCostDefinition;
    let mut groups = 0;
    let mut evidence = 0;
    for cost in costs {
        if costs.len() == 1 || !matches!(cost, AdditionalCostDefinition::RemoveAnyCounters { .. }) {
            groups += 1;
        }
        evidence += usize::from(matches!(cost, AdditionalCostDefinition::CollectEvidence(_)));
    }
    (groups, evidence)
}

#[allow(
    clippy::wildcard_imports,
    reason = "the private action shard preserves established game-module entry points"
)]
pub(super) use helpers::*;
