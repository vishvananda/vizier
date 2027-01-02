//! A question that is the only effect of its program. The ordinary owner of
//! the resolution asks it and applies the answer, also for one chosen mode
//! (rule 700.2). The instruction cursor, which a modal ability or spell
//! otherwise runs on, has no such question.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{ActionKind, Operation, Program};

/// Whether the program asks and does nothing else: a tap or untap, the card
/// of manifest dread, new targets, or a copy with its targets. One visit of each operation.
pub(super) fn is_all_of(program: &Program) -> bool {
    let mut questions = 0;
    only_reads_and_questions(&program.operations, &mut questions) && questions > 0
}

fn only_reads_and_questions(operations: &[Operation], questions: &mut usize) -> bool {
    operations.iter().all(|operation| {
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            return only_reads_and_questions(then_operations, questions)
                && only_reads_and_questions(else_operations, questions);
        }
        if let Operation::ApplyAction {
            kind:
                ActionKind::ChooseTappedState
                | ActionKind::ManifestFromInspectedLibraryTop
                | ActionKind::RetargetStackObject
                | ActionKind::CopyTargetSpell,
            ..
        } = operation
        {
            *questions += 1;
            return true;
        }
        matches!(operation, Operation::Return) || vizier_rules::choice_prefix::read_only(operation)
    })
}
