//! An error of the script names its action. The engine did not fail.
use super::{ComplianceError, Driver, MagicEngine, proto};
use vizier_magic::state::StepKind;

impl Driver {
    /// A block action needs an attack whose blocks are not yet declared
    /// (rule 509.1). Past that point the passes toward it cannot reach one.
    pub(super) fn require_block_window(
        engine: &MagicEngine,
        number: usize,
        action: &proto::action::Kind,
    ) -> Result<(), ComplianceError> {
        if !matches!(
            action,
            proto::action::Kind::Block(_) | proto::action::Kind::DeclareBlockers(_)
        ) {
            return Ok(());
        }
        let view = crate::fixture_projection::rules_view(engine, engine.players()[0]);
        let declared =
            view.turn.step == Some(StepKind::DeclareBlockers) && view.priority.holder.is_some();
        let past = matches!(
            view.turn.step,
            Some(
                StepKind::FirstStrikeCombatDamage | StepKind::CombatDamage | StepKind::EndOfCombat
            )
        );
        if view.combat.is_some() && !declared && !past {
            return Ok(());
        }
        Err(ComplianceError::invalid(format!(
            "action {number}: block has no attack that waits for blockers; add `hold` to the \
             attack and to each cast or activation before the block"
        )))
    }

    /// The final checkpoint cannot save a choice that the script leaves
    /// without an answer. `number` is the last action before it.
    pub(super) fn name_unanswered_choice(
        engine: &MagicEngine,
        number: usize,
        action: &proto::action::Kind,
        last: bool,
        error: ComplianceError,
    ) -> ComplianceError {
        if !last
            || !matches!(action, proto::action::Kind::Runner(_))
            || engine.serialization_record().in_flight.is_none()
        {
            return error;
        }
        ComplianceError::invalid(format!(
            "action {number}: the script ends at a choice that no action answers ({error})"
        ))
    }
}
