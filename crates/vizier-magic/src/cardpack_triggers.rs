use super::{AbilityDefinition, AbilityKind, AbilityTrait, CardDefId, CardPack, TriggerEventKind};
use vizier_content_magic::{TriggerSubject, ZoneChangeReasonFilter};

use std::{collections::BTreeMap, sync::Arc};
use vizier_content_magic::{AbilityDefId, AbilityZone, DefinitionCatalog, FaceDefId};

/// The triggered abilities of each face that wait in a graveyard.
pub(crate) type GraveyardTriggers = Arc<BTreeMap<FaceDefId, Vec<AbilityDefId>>>;

/// Whether the ability waits in a graveyard for a permanent to enter
/// (rule 113.6m).
pub(crate) fn graveyard_entry_observer(ability: &AbilityDefinition) -> bool {
    ability.active_zones.zones.contains(&AbilityZone::Graveyard)
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.observes(TriggerEventKind::ZoneChange)
                && trigger.to_zone == Some(AbilityZone::Battlefield)
        })
}

/// Whether the ability functions only in a graveyard and waits there for
/// another object to leave the battlefield or a graveyard (603.10a).
pub(crate) fn graveyard_departure_observer(ability: &AbilityDefinition) -> bool {
    ability.active_zones.zones == [AbilityZone::Graveyard]
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.observes(TriggerEventKind::ZoneChange)
                && (trigger.from_zone == Some(AbilityZone::Battlefield)
                    || trigger.from_zone == Some(AbilityZone::Graveyard)
                        && trigger.to_zone.is_none())
                && trigger.subject != TriggerSubject::Source
        })
}

/// Whether the ability functions only in a graveyard and waits there for
/// another card to be put into a graveyard, from anywhere or from some zone
/// (rules 113.6m and 603.6c).
fn graveyard_arrival_observer(ability: &AbilityDefinition) -> bool {
    ability.active_zones.zones == [AbilityZone::Graveyard]
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.observes(TriggerEventKind::ZoneChange)
                && trigger.to_zone == Some(AbilityZone::Graveyard)
                && trigger.from_zone != Some(AbilityZone::Battlefield)
                && trigger.subject != TriggerSubject::Source
        })
}

/// Whether the card waits for its own arrival in a graveyard, from anywhere,
/// from a hand or from a library (rule 603.6c).
fn graveyard_self_arrival_observer(ability: &AbilityDefinition) -> bool {
    ability.active_zones.zones == [AbilityZone::Graveyard]
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.observes(TriggerEventKind::ZoneChange)
                && trigger.to_zone == Some(AbilityZone::Graveyard)
                && matches!(
                    trigger.from_zone,
                    None | Some(AbilityZone::Hand | AbilityZone::Library)
                )
                && trigger.subject == TriggerSubject::Source
        })
}

/// Whether the ability functions only in a graveyard and waits there for
/// cards to be milled (rules 113.6m and 701.17a).
fn graveyard_mill_observer(ability: &AbilityDefinition) -> bool {
    ability.active_zones.zones == [AbilityZone::Graveyard]
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.observes(TriggerEventKind::ZoneChange)
                && matches!(
                    trigger.zone_change_reason,
                    ZoneChangeReasonFilter::Mill | ZoneChangeReasonFilter::MillByEachPlayer
                )
                && trigger.subject != TriggerSubject::Source
        })
}

/// Whether the ability waits in a graveyard for a permanent to enter or to
/// leave, for a card to arrive there, or for a mill.
pub(crate) fn graveyard_zone_observer(ability: &AbilityDefinition) -> bool {
    graveyard_entry_observer(ability)
        || graveyard_departure_observer(ability)
        || graveyard_arrival_observer(ability)
        || graveyard_self_arrival_observer(ability)
        || graveyard_mill_observer(ability)
}

/// Whether the ability functions only in exile and waits there for a zone
/// change or a cast (rules 113.6b and 702.62a). Haunt has its own sources.
fn exile_observer(ability: &AbilityDefinition) -> bool {
    ability.active_zones.zones == [AbilityZone::Exile]
        && ability.trigger.as_ref().is_some_and(|trigger| {
            (trigger.observes(TriggerEventKind::ZoneChange)
                || trigger.observes(TriggerEventKind::SpellCast))
                && trigger.observation_condition
                    != Some(vizier_content_magic::TriggerObservationCondition::HauntedCreatureDies)
        })
}

fn graveyard_cast_observer(ability: &AbilityDefinition) -> bool {
    ability.active_zones.zones.contains(&AbilityZone::Graveyard)
        && ability
            .trigger
            .as_ref()
            .is_some_and(|trigger| trigger.observes(TriggerEventKind::SpellCast))
}

/// Whether the ability waits in a graveyard for an act of a player, a draw, a
/// change of a life total, day or night, an attack, an activation or damage
/// (rule 113.6k).
fn graveyard_watch_observer(ability: &AbilityDefinition) -> bool {
    ability.active_zones.zones.contains(&AbilityZone::Graveyard)
        && ability.trigger.as_ref().is_some_and(|trigger| {
            std::iter::once(&trigger.event)
                .chain(&trigger.additional_events)
                .any(|event| {
                    matches!(
                        event,
                        TriggerEventKind::PlayerAction(_)
                            | TriggerEventKind::DrawCard
                            | TriggerEventKind::LifeGain
                            | TriggerEventKind::LifeChange
                            | TriggerEventKind::DayNightChanged
                            | TriggerEventKind::AttackersDeclared
                            | TriggerEventKind::AbilityActivated
                            | TriggerEventKind::Damage
                    )
                })
        })
}

// Index printed faces once. A verified prefix already covers all of its faces.
fn graveyard_index(
    catalog: &DefinitionCatalog,
    parent: Option<(&GraveyardTriggers, usize)>,
    waits: fn(&AbilityDefinition) -> bool,
) -> GraveyardTriggers {
    let (mut index, indexed) = parent.map_or_else(
        || (GraveyardTriggers::default(), 0),
        |(index, faces)| (Arc::clone(index), faces),
    );
    for face in catalog.faces.iter().skip(indexed) {
        for id in &face.abilities {
            if catalog.ability(*id).is_some_and(|ability| {
                ability.kind == AbilityKind::Triggered
                    && ability.traits.contains(&AbilityTrait::TriggeredAbility)
                    && ability.programs.resolution.is_some()
                    && waits(ability)
            }) {
                Arc::make_mut(&mut index)
                    .entry(face.id)
                    .or_default()
                    .push(*id);
            }
        }
    }
    index
}

impl CardPack {
    pub(super) fn graveyard_cast_index(
        catalog: &DefinitionCatalog,
        parent: Option<&Self>,
    ) -> GraveyardTriggers {
        graveyard_index(
            catalog,
            parent.map(|pack| (&pack.graveyard_cast_triggers, pack.catalog.faces.len())),
            graveyard_cast_observer,
        )
    }

    pub(super) fn graveyard_watch_index(
        catalog: &DefinitionCatalog,
        parent: Option<&Self>,
    ) -> GraveyardTriggers {
        graveyard_index(
            catalog,
            parent.map(|pack| (&pack.graveyard_watch_triggers, pack.catalog.faces.len())),
            graveyard_watch_observer,
        )
    }

    pub(super) fn exile_index(
        catalog: &DefinitionCatalog,
        parent: Option<&Self>,
    ) -> GraveyardTriggers {
        graveyard_index(
            catalog,
            parent.map(|pack| (&pack.exile_triggers, pack.catalog.faces.len())),
            exile_observer,
        )
    }

    pub(super) fn graveyard_entry_index(
        catalog: &DefinitionCatalog,
        parent: Option<&Self>,
    ) -> GraveyardTriggers {
        graveyard_index(
            catalog,
            parent.map(|pack| (&pack.graveyard_entry_triggers, pack.catalog.faces.len())),
            graveyard_zone_observer,
        )
    }

    pub(crate) fn graveyard_cast_sources<'a, T: 'a>(
        &'a self,
        cards: impl Iterator<Item = (T, FaceDefId)> + 'a,
    ) -> impl Iterator<Item = (T, &'a [AbilityDefId])> + 'a {
        cards.filter_map(|(object, face)| {
            let indexed = self.graveyard_cast_triggers.get(&face).map(Vec::as_slice);
            debug_assert!(
                indexed.into_iter().flatten().copied().eq(self
                    .catalog
                    .face(face)
                    .into_iter()
                    .flat_map(|row| self.trigger_definitions_for_face(
                        row.card,
                        Some(face),
                        TriggerEventKind::SpellCast
                    ))
                    .filter(|ability| ability.active_zones.zones.contains(&AbilityZone::Graveyard))
                    .map(|ability| ability.id))
            );
            indexed.map(|abilities| (object, abilities))
        })
    }

    pub fn zone_change_trigger_definitions(
        &self,
        id: CardDefId,
    ) -> impl Iterator<Item = &AbilityDefinition> {
        self.iter_abilities(id).filter(|ability| {
            ability.kind == AbilityKind::Triggered
                && ability.traits.contains(&AbilityTrait::TriggeredAbility)
                && ability
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.observes(TriggerEventKind::ZoneChange))
                && ability.programs.resolution.is_some()
        })
    }

    pub fn spell_cast_trigger_definitions(
        &self,
        id: CardDefId,
    ) -> impl Iterator<Item = &AbilityDefinition> {
        self.iter_abilities(id).filter(|ability| {
            ability.kind == AbilityKind::Triggered
                && ability.traits.contains(&AbilityTrait::TriggeredAbility)
                && ability
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.observes(TriggerEventKind::SpellCast))
                && ability.programs.resolution.is_some()
        })
    }

    pub fn becomes_target_trigger_definitions(
        &self,
        id: CardDefId,
    ) -> impl Iterator<Item = &AbilityDefinition> {
        self.iter_abilities(id).filter(|ability| {
            ability.kind == AbilityKind::Triggered
                && ability.traits.contains(&AbilityTrait::TriggeredAbility)
                && ability
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.observes(TriggerEventKind::BecomesTarget))
                && ability.programs.resolution.is_some()
        })
    }

    pub fn ability_activation_trigger_definitions(
        &self,
        id: CardDefId,
    ) -> impl Iterator<Item = &AbilityDefinition> {
        self.iter_abilities(id).filter(|ability| {
            ability.kind == AbilityKind::Triggered
                && ability.traits.contains(&AbilityTrait::TriggeredAbility)
                && ability
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.observes(TriggerEventKind::AbilityActivated))
                && ability.programs.resolution.is_some()
        })
    }

    pub fn combat_block_trigger_definitions(
        &self,
        id: CardDefId,
    ) -> impl Iterator<Item = &AbilityDefinition> {
        self.iter_abilities(id).filter(|ability| {
            ability.kind == AbilityKind::Triggered
                && ability.traits.contains(&AbilityTrait::TriggeredAbility)
                && ability.trigger.as_ref().is_some_and(|trigger| {
                    trigger.observes(TriggerEventKind::CombatBlock)
                        || trigger.observes(TriggerEventKind::CreatureBlocks)
                })
                && ability.programs.resolution.is_some()
        })
    }

    pub fn attackers_declared_trigger_definitions(
        &self,
        id: CardDefId,
    ) -> impl Iterator<Item = &AbilityDefinition> {
        self.iter_abilities(id).filter(|ability| {
            ability.kind == AbilityKind::Triggered
                && ability.traits.contains(&AbilityTrait::TriggeredAbility)
                && ability
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.observes(TriggerEventKind::AttackersDeclared))
                && ability.programs.resolution.is_some()
        })
    }

    pub fn attacker_unblocked_trigger_definitions(
        &self,
        id: CardDefId,
    ) -> impl Iterator<Item = &AbilityDefinition> {
        self.iter_abilities(id).filter(|ability| {
            ability.kind == AbilityKind::Triggered
                && ability.traits.contains(&AbilityTrait::TriggeredAbility)
                && ability
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.observes(TriggerEventKind::AttackerUnblocked))
                && ability.programs.resolution.is_some()
        })
    }

    pub fn permanent_tapped_trigger_definitions(
        &self,
        id: CardDefId,
    ) -> impl Iterator<Item = &AbilityDefinition> {
        self.permanent_tap_state_trigger_definitions(id, TriggerEventKind::PermanentTapped)
    }

    pub fn permanent_tap_state_trigger_definitions(
        &self,
        id: CardDefId,
        event: TriggerEventKind,
    ) -> impl Iterator<Item = &AbilityDefinition> {
        self.iter_abilities(id).filter(move |ability| {
            ability.kind == AbilityKind::Triggered
                && ability.traits.contains(&AbilityTrait::TriggeredAbility)
                && ability
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.observes(event))
                && ability.programs.resolution.is_some()
        })
    }

    pub fn step_or_phase_trigger_definitions(
        &self,
        id: CardDefId,
    ) -> impl Iterator<Item = &AbilityDefinition> {
        self.iter_abilities(id).filter(|ability| {
            ability.kind == AbilityKind::Triggered
                && ability.traits.contains(&AbilityTrait::TriggeredAbility)
                && ability
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.observes(TriggerEventKind::StepOrPhase))
                && ability.programs.resolution.is_some()
        })
    }

    pub fn state_trigger_definitions(
        &self,
        id: CardDefId,
    ) -> impl Iterator<Item = &AbilityDefinition> {
        self.iter_abilities(id).filter(|ability| {
            ability.kind == AbilityKind::Triggered
                && ability.traits.contains(&AbilityTrait::TriggeredAbility)
                && ability
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.observes(TriggerEventKind::StateTrigger))
                && ability.programs.resolution.is_some()
        })
    }
}
