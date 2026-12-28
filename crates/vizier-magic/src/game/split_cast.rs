use vizier_content_magic::{CardDefId, FaceDefId};
use vizier_core::{ObjectId, PlayerId};

use super::command::faulted;
use super::{CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::ModeId;

pub(super) fn mode_labels(
    engine: &MagicEngine,
    cursor: &super::in_flight::InFlightAction,
    modes: &[ModeId],
) -> Option<std::collections::BTreeMap<u32, String>> {
    use super::in_flight::InFlightSubject;
    let InFlightSubject::Cast(object) = cursor.subject else {
        return None;
    };
    if cursor.cast_face.is_some() {
        return None;
    }
    let definition = engine.card_definition(object)?;
    engine.pack.split_halves(definition)?;
    if modes != engine.split_cast_modes(object, cursor.decision_player) {
        return None;
    }
    let catalog = engine.pack.catalog();
    modes
        .iter()
        .map(|&id| {
            let face = catalog.face(engine.split_half_for_mode(definition, id)?)?;
            let name = catalog.registries.card_names.get(face.name)?;
            Some((id.0, name.external_id.clone()))
        })
        .collect()
}

impl MagicEngine {
    pub(super) fn project_split_face_index(&self, object: ObjectId) -> Option<u32> {
        let state = self.state.objects().get(object)?;
        if !matches!(state.role, crate::state::ObjectRole::Spell(_)) {
            return None;
        }
        let card = state.representation.card_like()?;
        if card.face.face_down.is_some() {
            return None;
        }
        let halves = self.pack.split_halves(card.card_definition()?)?;
        halves
            .iter()
            .position(|face| *face == card.face.face)
            .map(|index| u32::try_from(index).expect("two split halves"))
    }

    pub(super) fn retain_cast_face_selection(&self, object: ObjectId) -> bool {
        super::bestow::selected(self, object)
            || self.chose_adventure_face(object)
            || self
                .card_definition(object)
                .is_some_and(|id| self.pack.split_halves(id).is_some())
    }

    pub(super) fn select_split_half_for_mode(
        &mut self,
        object: ObjectId,
        player: PlayerId,
        selections: &[ModeId],
    ) -> Result<bool, CommandRejection> {
        let Some(definition) = self.card_definition(object) else {
            return Ok(false);
        };
        if self.pack.split_halves(definition).is_none()
            || self
                .in_flight
                .as_ref()
                .is_some_and(|pending| pending.cast_face.is_some())
        {
            return Ok(false);
        }
        let [selected] = selections else {
            return Err(CommandRejection::IllegalModeDecision);
        };
        let face = self
            .split_half_for_mode(definition, *selected)
            .ok_or(CommandRejection::IllegalModeDecision)?;
        if !self.split_cast_modes(object, player).contains(selected) {
            return Err(CommandRejection::IllegalModeDecision);
        }
        if self.pack.aftermath_keyword.is_some()
            && !super::aftermath::face_allowed(self, object, face, player)
        {
            return Err(CommandRejection::CastTimingRestriction);
        }
        if !self.pack.split_half_is_instant(face)
            && !self.pack.has_keyword(definition, "Flash")
            && super::controlled_play::cast_authority(
                self,
                super::in_flight::InFlightSubject::Cast(object),
                player,
            )
            .is_none()
            && !self.flash_permitted(player, object, Some(face))
            && !self.sorcery_timing(player)
        {
            return Err(CommandRejection::SorceryTiming);
        }
        let pending = self.in_flight.as_mut().expect("split half decision");
        pending.cast_face = Some(face);
        pending.refresh_hash();
        Ok(true)
    }

    pub(super) fn selected_spell_face(&self, object: ObjectId) -> Option<FaceDefId> {
        let card = self.card_definition(object)?;
        let definition = self.pack.catalog().card(card)?;
        // A card cast as an Adventure has the alternative characteristics
        // only (rule 715.3).
        if self.chose_adventure_face(object) {
            return super::adventure_layout::spell_face(&self.pack, card);
        }
        if self.pack.split_halves(card).is_none() {
            return self
                .state
                .has_objects_with_designations()
                .then(|| super::prepared::cast_face(self.rules_query(), object))
                .flatten()
                .or(Some(definition.default_face));
        }
        if let Some(face) = self
            .in_flight
            .as_ref()
            .filter(|pending| pending.subject == super::in_flight::InFlightSubject::Cast(object))
            .and_then(|pending| pending.cast_face)
        {
            return self.pack.split_half(card, face);
        }
        let state = self.state.objects().get(object)?;
        matches!(state.role, crate::state::ObjectRole::Spell(_))
            .then(|| state.representation.card_like().map(|card| card.face.face))
            .flatten()
            .and_then(|face| self.pack.split_half(card, face))
    }

    pub(super) fn split_half_for_mode(&self, card: CardDefId, mode: ModeId) -> Option<FaceDefId> {
        let halves = self.pack.split_halves(card)?;
        match mode.0 {
            1 => Some(halves[0]),
            2 => Some(halves[1]),
            3 => self.pack.fused_face(card),
            _ => None,
        }
    }

    pub(super) fn split_cast_modes(&self, object: ObjectId, player: PlayerId) -> Vec<ModeId> {
        let controlled = super::controlled_play::cast_authority(
            self,
            super::in_flight::InFlightSubject::Cast(object),
            player,
        )
        .is_some();
        [ModeId(1), ModeId(2), ModeId(3)]
            .into_iter()
            .filter(|mode| {
                self.card_definition(object)
                    .and_then(|card| self.split_half_for_mode(card, *mode))
                    .is_some_and(|face| {
                        (mode.0 != 3
                            || self.object_in_player_region(
                                object,
                                crate::state::ZoneKind::Hand,
                                player,
                            ))
                            && (self.pack.aftermath_keyword.is_none()
                                || super::aftermath::face_allowed(self, object, face, player))
                            && (!controlled
                                || self.preview_split_face(player, object, face).is_some_and(
                                    |preview| {
                                        super::controlled_play::cast_has_completion(
                                            &preview, object, player,
                                        )
                                    },
                                ))
                    })
            })
            .collect()
    }

    pub(super) fn suspend_for_split_half(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
    ) -> MagicOutcome {
        let modes = self.split_cast_modes(object, meta.player);
        let Ok(mut in_flight) = super::in_flight::InFlightAction::for_subject_modes(
            &self.state,
            meta,
            super::in_flight::InFlightSubject::Cast(object),
            1,
            1,
            modes,
        ) else {
            return faulted(EngineFault::DecisionRouting);
        };
        super::collect_evidence_cast::retain_choices(self, &mut in_flight);
        self.in_flight = Some(in_flight);
        self.pending_mode_decision().map_or_else(
            || faulted(EngineFault::DecisionRouting),
            MagicOutcome::SuspendedModes,
        )
    }
}

impl MagicEngine {
    /// Offer the initial face choice when any pinned half has a legal cast.
    pub(in crate::game) fn can_offer_split_spell(
        &self,
        viewer: PlayerId,
        object: ObjectId,
        prohibited: &[vizier_content_magic::ExpansionCode],
    ) -> bool {
        let Some(definition) = self.card_definition(object) else {
            return false;
        };
        if self.pack.split_halves(definition).is_none() {
            return false;
        }
        self.split_cast_modes(object, viewer)
            .into_iter()
            .filter_map(|mode| self.split_half_for_mode(definition, mode))
            .any(|face| {
                self.preview_split_face(viewer, object, face)
                    .is_some_and(|preview| {
                        preview.can_offer_cast_form_with(viewer, object, prohibited)
                    })
            })
    }

    fn preview_split_face(
        &self,
        viewer: PlayerId,
        object: ObjectId,
        face: FaceDefId,
    ) -> Option<Self> {
        let meta = MagicCommandMeta {
            match_id: self.match_id(),
            command_id: vizier_core::ClientCommandId(0),
            actor: vizier_core::ActorId(u64::from(viewer.0)),
            player: viewer,
            base_revision: self.state.revision,
            origin: super::CommandOrigin::Player,
        };
        let mut cursor = super::in_flight::InFlightAction::for_payment_cast(
            &self.state,
            meta,
            object,
            crate::state::StackChoices::default(),
        )
        .ok()?;
        cursor.cast_face = Some(face);
        if self.pack.fused_face(self.card_definition(object)?) == Some(face) {
            cursor.cast_choices.modes = vec![ModeId(1), ModeId(2)];
        }
        cursor.refresh_hash();
        let mut preview = self.clone();
        preview.in_flight = Some(cursor);
        Some(preview)
    }
}
