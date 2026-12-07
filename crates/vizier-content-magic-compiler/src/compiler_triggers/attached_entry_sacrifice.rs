//! An entering Aura can make its targeted player sacrifice another creature.

use crate::{
    AbilityAst, AbilityZone, PermanentType, ResolutionSacrificeChooser, ResolutionSacrificeSpec,
    SourceTapCondition, TargetSpecPredicate, TriggerControllerScope, TriggerPlayer, TriggerSpec,
    TriggerSubject,
};

pub(crate) fn sacrifice_other_creature() -> (AbilityAst, &'static str, &'static str) {
    let target_group = 1;
    let trigger = TriggerSpec {
        event: crate::TriggerEventKind::ZoneChange,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: Some(AbilityZone::Battlefield),
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        // The source noun is descriptive; identity already binds the entry.
        object_filter: None,
        controller_scope: TriggerControllerScope::SourceController,
        exclude_source: false,
        subject: TriggerSubject::Source,
        resolution_payment: None,
        resolution_sacrifice: Some(ResolutionSacrificeSpec {
            unless_opponent_counters: None,
            predicate: TargetSpecPredicate::PermanentTypesOtherThanAttachedObject(vec![
                PermanentType::Creature,
            ]),
            controller: TriggerPlayer::TargetPlayer { target_group },
            chooser: ResolutionSacrificeChooser::Controller,
            exclude_source: false,
            source_only: false,
            minimum: 1,
            effect_on: crate::ResolutionSacrificeOutcome::Always,
        }),
    };

    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(trigger),
            active_zones: vec![AbilityZone::Battlefield],
            targets: vec![crate::ability_spec::one(TargetSpecPredicate::Player)],
            mode_choice: None,
            effects: Vec::new(),
            duration: None,
        },
        "trigger.aura_enters_target_player_sacrifices_other_creature",
        "trigger.aura_entry_target_player_sacrifice",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        AbilityAst, PermanentType, ResolutionSacrificeChooser, TargetSpecPredicate,
        TriggerControllerScope, TriggerEventKind, TriggerPlayer, TriggerSubject,
    };

    pub(crate) fn target_player_chooses_a_creature_other_than_the_enchanted_creature() {
        let ability = crate::compiler_aura::compile_attached_fixture(
            "creature",
            "When this Aura enters, target player sacrifices a creature of their choice other than enchanted creature.",
        );
        let syntax = &ability.syntax_form;
        let mechanic = &ability.mechanic_id;
        let ast = ability.ast;

        assert_eq!(
            syntax,
            "trigger.aura_enters_target_player_sacrifices_other_creature"
        );
        assert_eq!(mechanic, "trigger.aura_entry_target_player_sacrifice");
        assert!(matches!(
            ast,
            AbilityAst::TriggeredEffects { trigger, targets, .. }
                if trigger.event == TriggerEventKind::ZoneChange
                    && trigger.to_zone == Some(crate::AbilityZone::Battlefield)
                    && trigger.controller_scope == TriggerControllerScope::SourceController
                    && trigger.subject == TriggerSubject::Source
                    && targets.len() == 1
                    && targets[0].predicate == TargetSpecPredicate::Player
                    && matches!(
                        trigger.resolution_sacrifice.as_ref(),
                        Some(spec)
                            if spec.controller == TriggerPlayer::TargetPlayer { target_group: 1 }
                                && spec.chooser == ResolutionSacrificeChooser::Controller
                                && spec.predicate == TargetSpecPredicate::PermanentTypesOtherThanAttachedObject(vec![PermanentType::Creature])
                    )
        ));
    }
}
