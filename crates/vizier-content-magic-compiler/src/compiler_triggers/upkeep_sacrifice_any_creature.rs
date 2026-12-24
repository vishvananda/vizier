#[cfg(test)]
use crate::{
    AbilityAst, PermanentType, ResolutionSacrificeOutcome, ResolutionSacrificeSpec,
    TargetSpecPredicate, TriggerControllerScope, TriggerPlayer, TriggerStep,
};

#[cfg(test)]
pub(crate) fn controller_sacrifices_creature() -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        crate::SourceTapCondition::Any,
    );
    trigger.resolution_sacrifice = Some(ResolutionSacrificeSpec {
        unless_opponent_counters: None,
        predicate: TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
        controller: TriggerPlayer::AbilityController,
        chooser: crate::ResolutionSacrificeChooser::Controller,
        exclude_source: false,
        source_only: false,
        minimum: 1,
        effect_on: ResolutionSacrificeOutcome::Unavailable,
    });
    (
        crate::ability_spec::trigger_ast(trigger, Vec::new()),
        "trigger.upkeep_controller_sacrifice_creature",
        "trigger.resolution_mandatory_creature_sacrifice",
    )
}

#[cfg(test)]
pub(super) use tests::assert_contract;

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn assert_contract() {
        requires_controller_chosen_creature_sacrifice_at_upkeep();
    }

    fn requires_controller_chosen_creature_sacrifice_at_upkeep() {
        let (ast, _, _) = controller_sacrifices_creature();
        assert!(matches!(
            ast,
            AbilityAst::TriggeredEffects { trigger, effects, .. }
                if trigger.step == Some(TriggerStep::Upkeep)
                    && trigger.controller_scope == TriggerControllerScope::SourceController
                    && effects.is_empty()
                    && trigger.resolution_sacrifice.as_ref().is_some_and(|spec| {
                        spec.minimum == 1
                            && !spec.exclude_source
                            && !spec.source_only
                            && spec.chooser == crate::ResolutionSacrificeChooser::Controller
                            && spec.predicate
                                == TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
                    })
        ));
    }
}
