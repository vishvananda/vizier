//! Export object references with explicit role and announcement vocabularies.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    Closure, Namespaces, ObjectReference, ObjectRole, SemanticInherentAnnouncement,
    SemanticObjectReferences, SemanticReferenceTarget, SimulationError, validate_size,
};

impl Closure<'_> {
    pub(super) fn inherent(
        &mut self,
        controller: vizier_core::PlayerId,
        kind: crate::state::InherentAbilityKind,
        subject: Option<&ObjectReference>,
    ) -> Result<SemanticInherentAnnouncement, SimulationError> {
        use crate::state::InherentAbilityKind;
        let subject = match kind {
            InherentAbilityKind::MonarchTransfer => {
                Some(self.reference(subject.ok_or(SimulationError::InvalidObservation)?)?)
            }
            InherentAbilityKind::IncreaseSpeed
            | InherentAbilityKind::MonarchDraw
            | InherentAbilityKind::TakeInitiative(_)
            | InherentAbilityKind::VentureIntoUndercity
            | InherentAbilityKind::Radiation
            | InherentAbilityKind::Planeswalking
                if subject.is_none() =>
            {
                None
            }
            InherentAbilityKind::IncreaseSpeed
            | InherentAbilityKind::MonarchDraw
            | InherentAbilityKind::TakeInitiative(_)
            | InherentAbilityKind::VentureIntoUndercity
            | InherentAbilityKind::Radiation
            | InherentAbilityKind::Planeswalking => {
                return Err(SimulationError::InvalidObservation);
            }
        };
        Ok(SemanticInherentAnnouncement {
            controller,
            kind,
            subject,
        })
    }

    pub(super) fn references(
        &mut self,
        state: &crate::state::ObjectState,
        namespaces: &mut Namespaces,
    ) -> Result<SemanticObjectReferences, SimulationError> {
        let (object, role) = (state.id, &state.role);
        let (source, choices, announcer) = match role {
            ObjectRole::Spell(spell) => (None, Some(&spell.choices), Some(spell.controller)),
            ObjectRole::StackAbility(ability) => (
                Some(self.reference(&ability.source)?),
                Some(&ability.choices),
                Some(ability.controller),
            ),
            ObjectRole::ZoneCard
            | ObjectRole::Permanent(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. } => (None, None, None),
        };
        let Some(choices) = choices else {
            return Ok(SemanticObjectReferences {
                source_control_epoch: None,
                source,
                spell_is_copy: false,
                choices: None,
                sneak_defender: None,
                paid_cost: None,
                activated: None,
                triggered: None,
                inherent: if let ObjectRole::InherentAbility(ability) = role {
                    Some(self.inherent(
                        ability.controller,
                        ability.kind,
                        ability.subject.as_ref(),
                    )?)
                } else {
                    None
                },
                target_groups: Vec::new(),
                ordered: Vec::new(),
            });
        };
        let own_selection = announcer == Some(self.context.view.viewer);
        // A staged spell's first resolution choice names the sacrificed
        // permanent's public snapshot. The later library selection is public
        // only when its choice rule explicitly reveals it. The player's
        // decision authority shares their private inspection.
        let public_sacrifice = matches!(role, ObjectRole::Spell(spell)
            if self.engine.active_flow().stack.live_resolving() == Some(object)
                && matches!(spell.choices.ordered_objects.as_slice(), [ObjectReference::LastKnown(_)])
                && crate::game::resolution_staged_spell::current_object_choice(self.engine, object)
                    .is_some());
        let staged_payment = !own_selection
            && matches!(role, ObjectRole::Spell(spell)
            if self.engine.active_flow().stack.live_resolving() == Some(object)
                && matches!(spell.choices.ordered_objects.as_slice(),
                    [ObjectReference::LastKnown(_), ObjectReference::Live(_)])
                && crate::game::resolution_staged_spell::current_payment_choices(self.engine, object)
                    .is_some());
        let revealed_selection = staged_payment
            && crate::game::resolution_staged_spell::payment_selection_revealed(
                self.engine,
                object,
            );
        let authorized_selection = announcer
            .and_then(|player| self.engine.decision_authority(player))
            == Some(self.context.view.viewer);
        let library_order =
            crate::game::resolution_object_set_choice::pending_library_order(self.engine, object);
        let redacted = if library_order && !authorized_selection {
            let mut permitted = choices.clone();
            permitted.ordered_objects.clear();
            Some(permitted)
        } else {
            (staged_payment && !revealed_selection && !authorized_selection).then(|| {
                let mut permitted = choices.clone();
                permitted.ordered_objects.truncate(1);
                permitted
            })
        };
        let permitted = redacted.as_ref().unwrap_or(choices);
        let public_activation = matches!(role, ObjectRole::StackAbility(ability)
            if super::super::semantic_announcement_visibility::public_activation_selection(self.engine, Some(self.context.view.viewer), ability));
        let public_spell_cost = matches!(role, ObjectRole::Spell(spell)
            if super::super::semantic_announcement_visibility::public_spell_selection(self.engine, Some(self.context.view.viewer), state, &spell.choices));
        let public_trigger = matches!(role, ObjectRole::StackAbility(ability)
            if super::super::semantic_announcement_visibility::public_trigger_selection(self.engine, ability));
        let selection_visible = public_trigger
            || own_selection
            || public_sacrifice
            || staged_payment
            || (library_order && authorized_selection)
            || public_activation
            || public_spell_cost;
        validate_size(permitted, selection_visible)?;
        let target_groups = choices
            .target_groups
            .iter()
            .map(|group| {
                group
                    .targets
                    .iter()
                    .map(|target| self.target(target))
                    .collect()
            })
            .collect::<Result<_, _>>()?;
        let (locked, payment, spell_is_copy) = match role {
            ObjectRole::Spell(spell) => (
                Some(&spell.cost),
                &spell.payment,
                match spell.cast_via {
                    crate::state::CastMethod::Copy => true,
                    crate::state::CastMethod::Normal | crate::state::CastMethod::Alternative(_) => {
                        false
                    }
                },
            ),
            ObjectRole::StackAbility(ability) => {
                (ability.activation_cost.as_ref(), &ability.payment, false)
            }
            ObjectRole::ZoneCard
            | ObjectRole::Permanent(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. } => return Err(SimulationError::InvalidObservation),
        };
        let intrinsic = match role {
            ObjectRole::Spell(spell) => self.intrinsic_spell_cost(object, spell),
            ObjectRole::ZoneCard
            | ObjectRole::Permanent(_)
            | ObjectRole::StackAbility(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. } => None,
        };
        let paid_cost = super::super::semantic_costs::export(
            intrinsic.as_ref().or(locked),
            payment,
            |source| self.cost_source(source),
            |event| namespaces.events.bind(*event),
        )?;
        let (activated, triggered) = match role {
            ObjectRole::StackAbility(ability) => match ability.kind {
                crate::state::StackAbilityKind::Activated => (
                    Some(super::super::semantic_activation::export(
                        self.engine,
                        self.context.view.viewer,
                        ability,
                        &mut namespaces.history,
                        |reference| self.reference(reference),
                    )?),
                    None,
                ),
                crate::state::StackAbilityKind::Triggered { .. } => {
                    let filtered = redacted.as_ref().map(|choices| {
                        let mut ability = ability.as_ref().clone();
                        ability.choices = choices.clone();
                        ability
                    });
                    let mut announcement = super::super::semantic_trigger_payload::export(
                        self.engine,
                        self.context.view.viewer,
                        filtered.as_ref().unwrap_or(ability),
                        |reference| self.reference(reference),
                    )?;
                    announcement
                        .export_registered_timestamp(self.engine, &mut namespaces.history)?;
                    (None, Some(announcement))
                }
                crate::state::StackAbilityKind::ReflexiveTriggered { .. } => (None, None),
            },
            ObjectRole::Spell(_)
            | ObjectRole::ZoneCard
            | ObjectRole::Permanent(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. } => (None, None),
        };
        // An ordered selection may name an object that has already left, the
        // sacrificed permanent being the ordinary case, so it maps through
        // the reference binder rather than the live-target one.
        let ordered = permitted
            .ordered_objects
            .iter()
            .map(|object| Ok(SemanticReferenceTarget::Object(self.reference(object)?)))
            .collect::<Result<Vec<_>, SimulationError>>()?;
        Ok(SemanticObjectReferences {
            source,
            spell_is_copy,
            sneak_defender: crate::game::sneak_recipient::export_defender(
                permitted.sneak_defender.as_ref(),
                |reference| self.reference(reference),
            )?,
            choices: Some(super::super::semantic_announcements::export(
                permitted,
                selection_visible,
                |source| self.reference(source),
            )?),
            paid_cost: Some(paid_cost),
            activated,
            triggered,
            inherent: None,
            source_control_epoch: match role {
                ObjectRole::StackAbility(ability) => ability.source_control_epoch,
                ObjectRole::Spell(_)
                | ObjectRole::ZoneCard
                | ObjectRole::Permanent(_)
                | ObjectRole::InherentAbility(_)
                | ObjectRole::Emblem { .. } => None,
            }
            .map(|time| namespaces.history.timestamp(time))
            .transpose()?,
            target_groups,
            ordered,
        })
    }
}
