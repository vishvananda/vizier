//! Which abilities resolve a copy of the spell that they target.
//!
//! The owner is `copy_spell::resolve_ability`. It reads one effect, the copy,
//! and the spell that the effect names: its copiable values, its announced
//! choices and, for new targets, the targets that its face accepts (rule
//! 707.10). A copy of a permanent spell enters as a token (rule 707.10f).
//!
//! Work: constant.

use vizier_content_magic::{
    AbilityDefinition, AbilityKind, ProgramId, StackKinds, StackObjectTarget, TargetObjectDomain,
    TargetPredicate,
};
use vizier_rules::{ActionKind, ProgramInvocations};

/// `supports_context` has already required isolated actions and no resolution
/// object choice, payment or subgame.
pub(super) fn supports_ability(
    definition: &AbilityDefinition,
    id: ProgramId,
    invocations: &ProgramInvocations,
) -> bool {
    // The copy reads the one object that the one target names.
    let [target] = definition.targets.as_slice() else {
        return false;
    };
    target.minimum == 1
        && target.maximum == 1
        // An object that is not a spell gives the owner nothing to copy.
        && names_only_a_spell(&target.predicate)
        // A spell ability resolves through `copy_spell::resolve_spell`.
        && matches!(
            definition.kind,
            AbilityKind::Activated | AbilityKind::Triggered
        )
        // After the choice of new targets the owner evaluates the program
        // again. It reads no announced mode and no number chosen on the way,
        // and a sacrifice has its own plan, which cannot hold a copy.
        && definition.programs.resolution == Some(id)
        && definition.mode_choice.is_none()
        && definition.resolution_number_choice.is_none()
        && definition.resolution_sacrifice.is_none()
        // The effect list is exactly the copy.
        && invocations.actions.len() == 1
        && invocations.actions[0].kind == ActionKind::CopyTargetSpell
}

/// Whether every object that the predicate admits is a spell on the stack.
fn names_only_a_spell(predicate: &TargetPredicate) -> bool {
    matches!(
        predicate,
        TargetPredicate::Spell
            | TargetPredicate::SpellWithSingleTarget
            | TargetPredicate::StackObject(StackObjectTarget {
                kinds: StackKinds::SPELL,
                ..
            })
            | TargetPredicate::SpellNoncreature
            | TargetPredicate::SpellWithSingleTargetAtChosenXHalfManaValue
            | TargetPredicate::SpellTypes(_)
            | TargetPredicate::SpellSubtypes(_)
            | TargetPredicate::SpellColors(_)
            | TargetPredicate::GiftConditionalSpellTypes(_)
            | TargetPredicate::SpellTargetingSource
            | TargetPredicate::SpellTargetingSourceControllerPermanent { .. }
            | TargetPredicate::SpellCardTypesTargetingSourceControllerPermanent { .. }
            | TargetPredicate::SpellCharacteristics { .. }
            | TargetPredicate::ObjectMatching {
                domain: TargetObjectDomain::Spell,
                ..
            }
    )
}
