use super::{AbilityDefinition, AbilityKind, AbilityTrait, CardDefId, CardPack, TriggerEventKind};

impl CardPack {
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

    pub fn land_play_trigger_definitions(
        &self,
        id: CardDefId,
    ) -> impl Iterator<Item = &AbilityDefinition> {
        self.iter_abilities(id).filter(|ability| {
            ability.kind == AbilityKind::Triggered
                && ability.traits.contains(&AbilityTrait::TriggeredAbility)
                && ability
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.observes(TriggerEventKind::LandPlayed))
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
