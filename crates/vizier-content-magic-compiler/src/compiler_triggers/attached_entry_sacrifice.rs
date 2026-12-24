//! An entering Aura can make its targeted player sacrifice another creature.

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn target_player_chooses_a_creature_other_than_the_enchanted_creature() {
        let ability = crate::compiler_aura::compile_attached_fixture(
            "creature",
            "When this Aura enters, target player sacrifices a creature of their choice other than enchanted creature.",
        );
        let trigger = ability.spec.trigger.as_ref().expect("entry trigger");
        assert_eq!(trigger.event, crate::TriggerEventKind::ZoneChange);
        assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Battlefield));
        assert_eq!(trigger.subject, crate::TriggerSubject::Source);
        assert!(matches!(ability.spec.targets.as_slice(),
            [target] if target.predicate == crate::TargetSpecPredicate::Player));
        assert!(matches!(trigger.resolution_sacrifice.as_ref(),
            Some(spec) if spec.controller == crate::TriggerPlayer::TargetPlayer { target_group: 1 }
                && spec.chooser == crate::ResolutionSacrificeChooser::Controller
                && spec.predicate == crate::TargetSpecPredicate::PermanentTypesOtherThanAttachedObject(vec![crate::PermanentType::Creature])));
    }
}
