//! Resolve the optional nontarget promise before the other announcement stages.
use super::{ComplianceError, Driver, proto};
use vizier_core::{ClientCommandId, PlayerId};
use vizier_magic::{MagicCommand, MagicEngine, MagicOutcome, Target};
impl Driver {
    pub(super) fn announce_gift(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        command_id: ClientCommandId,
        choices: Option<&proto::ChoiceSet>,
        mut outcome: MagicOutcome,
    ) -> Result<MagicOutcome, ComplianceError> {
        if let Some(decision) = engine.pending_gift_decision() {
            let value = choices
                .and_then(|choices| choices.choices.iter().find(|choice| choice.occurrence == 0))
                .and_then(|choice| choice.value.as_ref())
                .and_then(|value| value.kind.as_ref());
            let targets = match value {
                None | Some(proto::value::Kind::Boolean(false)) => Vec::new(),
                Some(proto::value::Kind::Player(player)) => {
                    vec![Target::Player(*self.players.get(player).ok_or_else(
                        || ComplianceError::invalid("unknown gift opponent"),
                    )?)]
                }
                _ => {
                    return Err(ComplianceError::invalid(
                        "gift choice requires an opponent or false",
                    ));
                }
            };
            outcome = self.submit(
                engine,
                Self::meta(engine, actor, command_id),
                MagicCommand::ChooseTargets {
                    decision_id: decision.id,
                    decision_revision: decision.expected_revision,
                    groups: vec![vizier_magic::TargetSelection {
                        group_id: 0,
                        targets,
                        divisions: Vec::new(),
                    }],
                },
            )?;
        }
        Ok(outcome)
    }
}
