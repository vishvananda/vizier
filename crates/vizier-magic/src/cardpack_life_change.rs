impl CardPack {
    pub fn life_change_trigger_definitions(
        &self,
        id: CardDefId,
    ) -> impl Iterator<Item = &AbilityDefinition> {
        self.iter_abilities(id).filter(|ability| {
            ability.kind == AbilityKind::Triggered
                && ability.traits.contains(&AbilityTrait::TriggeredAbility)
                && ability.trigger.as_ref().is_some_and(|trigger| {
                    trigger.observes(TriggerEventKind::LifeChange)
                        || trigger.observes(TriggerEventKind::LifeGain)
                })
                && ability.programs.resolution.is_some()
        })
    }
}
