//! Ingest composes the shared prefix move with Magic's damage-trigger binding.
use vizier_rules::{Operation, Program, ProgramKind, RegionKind};

/// The damage observation binds the damaged player to the prefix move.
#[must_use]
pub fn program() -> Program {
    let mut program = vizier_content_text::top_region_move::program(
        vizier_content_text::IntegerOperand::Constant(1),
        false,
        false,
        [RegionKind::Library, RegionKind::Exile],
        false,
    );
    program.kind = ProgramKind::TriggerResolution;
    // Exile is shared; the captured player owns only the source library.
    if let Operation::ResolveRegion { owner, .. } = &mut program.operations[1] {
        *owner = None;
    }
    program
}
