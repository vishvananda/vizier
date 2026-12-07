use crate::{AbilityAst, EffectSpec, TriggerControllerScope, TriggerStep, TriggerSubject};

pub(crate) fn attached_artifact_copy_and_same_name_win_trigger_compiles() {
    let ability = crate::compiler_aura::compile_attached_fixture(
        "artifact",
        "At the beginning of your upkeep, create a token that's a copy of enchanted artifact. Then if you control eight or more artifacts with the same name as one another, you win the game.",
    );
    let ast = ability.ast;
    let AbilityAst::TriggeredEffects {
        trigger, effects, ..
    } = ast
    else {
        panic!("expected a triggered ability");
    };
    assert_eq!(trigger.step, Some(TriggerStep::Upkeep));
    assert_eq!(
        trigger.controller_scope,
        TriggerControllerScope::SourceController
    );
    assert_eq!(trigger.subject, TriggerSubject::AttachedObject);
    assert!(matches!(
        effects.as_slice(),
        [
            EffectSpec::CreateToken { .. },
            EffectSpec::WinIfArtifactNameGroupAtLeast { minimum: 8 }
        ]
    ));
}
