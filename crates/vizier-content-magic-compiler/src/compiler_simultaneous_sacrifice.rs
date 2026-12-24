//! Compile the nontargeted choices, retaining any separately announced player.
use vizier_content_magic::{
    crafted_attacker_program,
    simultaneous_sacrifice::{SacrificeScope, program, trigger_program},
};
use vizier_rules::Program;

use crate::{AbilityKind, AbilitySpec, EffectSpec, TargetSpecPredicate, ability_spec::one};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Followup {
    Damage(i64),
    OptionalCraftedAttacker,
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [EffectSpec::SimultaneousSacrifice { pair, followup }] = spec.effects.as_slice() else {
        return None;
    };
    if *followup == Some(Followup::OptionalCraftedAttacker) {
        return (spec.kind == AbilityKind::Triggered
            && spec.targets.is_empty()
            && *pair == crafted_attacker_program::OPPONENT_NONLAND
            && spec.trigger.as_ref()
                == Some(&crate::compiler_triggers::source_attack_draw::source_attack_trigger()))
        .then(crafted_attacker_program::program);
    }
    let following_damage = match followup {
        Some(Followup::Damage(damage)) => Some(*damage),
        None => None,
        Some(Followup::OptionalCraftedAttacker) => return None,
    };
    let correct_targets = match pair.scope {
        SacrificeScope::Player => spec.targets == [one(TargetSpecPredicate::Player)],
        SacrificeScope::Opponents | SacrificeScope::Players => {
            spec.targets.is_empty() && following_damage.is_none()
        }
    };
    if !correct_targets {
        return None;
    }
    match spec.kind {
        AbilityKind::Spell => Some(program(*pair, following_damage)),
        AbilityKind::Triggered if pair.role_count() == Some(1) && following_damage.is_none() => {
            Some(trigger_program(*pair))
        }
        AbilityKind::Activated | AbilityKind::Triggered | AbilityKind::Static => None,
    }
}
