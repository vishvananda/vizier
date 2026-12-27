use vizier_core::{ClientCommandId, PlayerId};
use vizier_magic::{MagicEngine, MagicOutcome, state::ModeId};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{
    ActionStatus, ComplianceError, Driver, acts_for, answered, cast_mode_groups,
    object_choice::choice_source_matches, outcome_status,
};
use std::collections::BTreeSet;

impl Driver {
    pub(super) fn cast_modes(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        command_id: ClientCommandId,
        choices: Option<&proto::ChoiceSet>,
        outcome: MagicOutcome,
    ) -> Result<std::ops::ControlFlow<ActionStatus, MagicOutcome>, ComplianceError> {
        let mut used_groups = BTreeSet::new();
        let mut outcome = outcome;
        while let MagicOutcome::SuspendedModes(decision) = &outcome {
            // Another player's choice is a later step of the script.
            if decision.player != actor {
                break;
            }
            let Some((occurrence, command)) =
                cast_mode_groups::next_response(choices, &used_groups, decision)?
            else {
                return Ok(std::ops::ControlFlow::Break(ActionStatus::Rejected(
                    "chosen mode is not legal for this spell".to_owned(),
                )));
            };
            used_groups.insert(occurrence);
            outcome = self.submit(engine, Self::meta(engine, actor, command_id), command)?;
        }
        // A failed engine submission is never evidence that a declared choice
        // is illegal, even when later mode groups have not been consumed.
        if matches!(
            outcome,
            MagicOutcome::Faulted(_) | MagicOutcome::WorkYield(_)
        ) {
            outcome_status(&outcome)?;
        }
        // An explicit choice must be answered by the engine, never silently
        // discarded when a different cast form has no mode decision.
        if choices.is_some_and(|choices| {
            choices
                .mode_groups
                .iter()
                .any(|group| !used_groups.contains(&group.occurrence))
        }) {
            return Ok(std::ops::ControlFlow::Break(ActionStatus::Rejected(
                "spell did not offer the declared mode choice".to_owned(),
            )));
        }
        Ok(std::ops::ControlFlow::Continue(outcome))
    }

    pub(super) fn choose_mode(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::GeneralChoiceAction,
        next: Option<&proto::action::Kind>,
        pending: &vizier_magic::PendingModeDecision,
    ) -> Result<ActionStatus, ComplianceError> {
        if !acts_for(engine, pending.authority, actor) {
            return Ok(ActionStatus::Rejected(
                "choice actor is not the decision authority".to_owned(),
            ));
        }
        let declared_source = self.object(engine, &action.source)?;
        if action.occurrence != 0 || !choice_source_matches(engine, pending.spell, declared_source)
        {
            return Ok(ActionStatus::Rejected(
                "choice source does not match the resolving spell".to_owned(),
            ));
        }
        // A card type that exists and is not offered is an illegal choice, as
        // one that the engine refuses is.
        if let Some(proto::value::Kind::RuleKey(name)) =
            action.value.as_ref().and_then(|value| value.kind.as_ref())
            && let Some(types) = engine.pending_named_modes(pending.id)
            && !types
                .iter()
                .any(|(_, candidate)| candidate.eq_ignore_ascii_case(name))
            && engine
                .card_pack()
                .catalog()
                .registries
                .card_types
                .id_for(name)
                .is_some()
        {
            return Ok(ActionStatus::Rejected(
                "choice is not an offered card type".to_owned(),
            ));
        }
        let ordinals = match action.value.as_ref().and_then(|value| value.kind.as_ref()) {
            Some(proto::value::Kind::RuleKey(name)) => {
                if let Some(types) = engine.pending_named_modes(pending.id) {
                    types.into_iter().find_map(|(mode, candidate)| {
                        candidate.eq_ignore_ascii_case(name).then_some(vec![mode])
                    })
                } else {
                    engine
                        .card_pack()
                        .catalog()
                        .registries
                        .subtypes
                        .id_for(name)
                        .map(|id| vec![ModeId(id.index() + 1)])
                }
            }
            Some(proto::value::Kind::Integer(value)) => u32::try_from(*value)
                .ok()
                .filter(|value| *value > 0)
                .map(|value| vec![ModeId(value)]),
            Some(proto::value::Kind::List(list)) => list
                .values
                .iter()
                .map(|value| {
                    let Some(proto::value::Kind::Integer(ordinal)) = value.kind.as_ref() else {
                        return None;
                    };
                    u32::try_from(*ordinal)
                        .ok()
                        .filter(|value| *value > 0)
                        .map(ModeId)
                })
                .collect::<Option<Vec<_>>>(),
            _ => None,
        }
        .ok_or_else(|| ComplianceError::invalid("mode choice requires positive ordinals"))?;
        let Some(command) = pending.choose_modes(ordinals) else {
            return Ok(ActionStatus::Rejected(
                "chosen modes are not eligible".to_owned(),
            ));
        };
        let command_id = engine
            .pending_command_id()
            .ok_or_else(|| ComplianceError::fault("mode choice lost its suspended command"))?;
        let outcome = self.submit(
            engine,
            Self::decision_meta(engine, actor, pending.player, command_id),
            command,
        )?;
        answered(engine, &outcome, next)
    }
}
