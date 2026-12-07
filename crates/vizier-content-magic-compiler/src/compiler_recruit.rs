//! CR 701.70: one typed keyword action, independent of its printed host.
use crate::{AbilityAst, AbilityKind, EffectSpec};
use vizier_rules::{Program, ProgramKind};

pub(super) fn recruit() -> EffectSpec {
    EffectSpec::Recruit {
        token: crate::compiler_token::creature_token(
            "Human Soldier Token",
            vec![crate::ManaColor::White],
            &["Human", "Soldier"],
            1,
            1,
        ),
    }
}
pub(super) fn controller_attack(effect: EffectSpec) -> AbilityAst {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::BeginningOfCombat,
        crate::TriggerControllerScope::SourceController,
        crate::SourceTapCondition::Any,
    );
    trigger.event = crate::TriggerEventKind::AttackersDeclared;
    trigger.step = None;
    crate::ability_spec::trigger_ast(trigger, vec![effect])
}

pub(super) fn lower(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    let EffectSpec::Recruit { .. } = effect else {
        return None;
    };
    vizier_content_magic::recruit_program(match kind {
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Spell | AbilityKind::Activated => ProgramKind::Resolution,
        AbilityKind::Static => return None,
    })
}

#[cfg(test)]
#[path = "compiler_recruit_tests.rs"]
pub(crate) mod tests;
