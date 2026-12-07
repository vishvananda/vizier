use crate::TargetPredicate;

use super::TokenBuilder;

pub(super) fn append(output: &mut TokenBuilder, predicate: &TargetPredicate) {
    match predicate {
        TargetPredicate::PermanentTypesMatchingTarget { .. } => {
            output.text("permanent of that type");
        }
        TargetPredicate::CreatureWithoutSharedTypesWithTarget { .. } => {
            super::super::fight_render::append_target_phrase(output);
        }
        TargetPredicate::DefendingPlayerCreature => {
            output.text("creature defending player controls");
        }
        _ => unreachable!("creature target predicate"),
    }
}
