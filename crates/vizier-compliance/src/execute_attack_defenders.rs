use super::{ComplianceError, Driver, MagicEngine, proto};
use vizier_core::PlayerId;
use vizier_magic::{
    AttackerDefender,
    state::{DefenderRef, ObjectReference},
};

impl Driver {
    pub(super) fn attack_defender_choices(
        &self,
        engine: &MagicEngine,
        attackers: &[String],
        default: Option<&proto::TargetRef>,
        choices: &[proto::AttackerDefenderChoice],
    ) -> Result<(PlayerId, Vec<AttackerDefender>), ComplianceError> {
        let default = self.attack_defender(engine, default)?;
        let player = match &default {
            DefenderRef::Player(player) => *player,
            DefenderRef::Planeswalker(ObjectReference::Live(object)) => {
                let controller = engine
                    .current_characteristics(*object)
                    .ok()
                    .and_then(|current| current.controller)
                    .ok_or_else(|| ComplianceError::fault("attack defender has no controller"))?;
                // A Siege is attacked at its own controller's side too (rule
                // 310.9b). Each such attacker names the permanent below, so
                // the declaration only needs a defending player.
                crate::fixture_projection::rules_view(engine, controller)
                    .combat
                    .as_ref()
                    .filter(|combat| !combat.defenders.contains(&controller))
                    .and_then(|combat| combat.defenders.first().copied())
                    .unwrap_or(controller)
            }
            DefenderRef::Planeswalker(ObjectReference::LastKnown(_)) | DefenderRef::Battle(_) => {
                return Err(ComplianceError::fault("unsupported attack defender"));
            }
        };
        let mut result = choices
            .iter()
            .map(|choice| {
                Ok(AttackerDefender {
                    attacker: self.object(engine, &choice.attacker)?,
                    defender: self.attack_defender(engine, choice.defender.as_ref())?,
                })
            })
            .collect::<Result<Vec<_>, ComplianceError>>()?;
        if !matches!(default, DefenderRef::Player(_)) {
            for alias in attackers {
                let attacker = self.object(engine, alias)?;
                if !result.iter().any(|choice| choice.attacker == attacker) {
                    result.push(AttackerDefender {
                        attacker,
                        defender: default.clone(),
                    });
                }
            }
        }
        Ok((player, result))
    }

    fn attack_defender(
        &self,
        engine: &MagicEngine,
        target: Option<&proto::TargetRef>,
    ) -> Result<DefenderRef, ComplianceError> {
        match target
            .and_then(|target| target.kind.as_ref())
            .ok_or_else(|| ComplianceError::fault("missing attack defender"))?
        {
            proto::target_ref::Kind::Player(name) => self
                .players
                .get(name)
                .copied()
                .map(DefenderRef::Player)
                .ok_or_else(|| ComplianceError::fault("unknown defending player")),
            proto::target_ref::Kind::Object(alias) => self
                .object(engine, alias)
                .map(|object| DefenderRef::Planeswalker(ObjectReference::Live(object))),
            proto::target_ref::Kind::Team(_) | proto::target_ref::Kind::LastKnown(_) => {
                Err(ComplianceError::fault("unsupported attack defender"))
            }
        }
    }
}

/// Reports whether the next action needs the priority window that opens after
/// blockers are declared. Abilities restricted to the declare blockers step are
/// activated there, so combat settles only when no such action follows.
pub(super) fn uses_post_block_priority(kind: &proto::action::Kind) -> bool {
    matches!(
        kind,
        proto::action::Kind::Cast(_)
            | proto::action::Kind::BeginCast(_)
            | proto::action::Kind::Activate(_)
            | proto::action::Kind::PassPriority(_)
    )
}
