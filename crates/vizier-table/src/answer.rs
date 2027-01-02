#![forbid(unsafe_code)]
#![forbid(clippy::wildcard_enum_match_arm)]

//! Turns a wire answer into the engine command its prompt stands for.

use std::collections::BTreeMap;
use std::fmt::Display;

use magic_table_proto::decision::{AttackPick, BlockPick, TargetSlotPick};
use magic_table_proto::{AnswerSpec, ChoiceId, ObjHandle, RejectionReasonCode};
use vizier_core::{ObjectId, PlayerId};
use vizier_magic::{BlockAssignment, MagicCommand, ManaPaymentChoice};

use crate::prompt::{
    DecisionRef, MappingKind, ObjectSelectionMode, TargetSlotMapping, build_attacker_defender,
    build_target_selection,
};

/// Why an answer is none to its prompt. The detail repeats only what the
/// prompt and the answer say.
#[derive(Debug)]
pub(crate) struct Refusal {
    pub(crate) code: RejectionReasonCode,
    pub(crate) detail: String,
}

impl Refusal {
    pub(crate) fn new(code: RejectionReasonCode, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
        }
    }

    fn unknown(what: &str, name: &impl Display) -> Self {
        Self::new(
            RejectionReasonCode::UnknownChoiceOrHandle,
            format!("unknown {what} '{name}'"),
        )
    }

    fn count(what: &str, min: usize, max: usize, got: usize) -> Self {
        Self::new(
            RejectionReasonCode::ConstraintUnsatisfied,
            format!("{what} takes {min} to {max}, got {got}"),
        )
    }
}

/// The one command that `payload` stands for under the prompt's mapping.
pub(crate) fn command_for(
    kind: &MappingKind,
    payload: &AnswerSpec,
) -> Result<MagicCommand, Refusal> {
    match (kind, payload) {
        (MappingKind::Discrete(commands), AnswerSpec::Choose { choice_id }) => commands
            .get(choice_id)
            .cloned()
            .ok_or_else(|| Refusal::unknown("choice_id", &choice_id.0)),
        (MappingKind::Targets { decision, slots }, AnswerSpec::Targets { slots: picks }) => {
            targets(*decision, slots, picks)
        }
        (
            MappingKind::Objects {
                decision,
                by_choice,
                min,
                max,
                mode,
            },
            AnswerSpec::Objects { choice_ids },
        ) => {
            if !(*min..=*max).contains(&choice_ids.len()) {
                return Err(Refusal::count("the prompt", *min, *max, choice_ids.len()));
            }
            let objects = look_up(by_choice, choice_ids, "object choice_id")?;
            Ok(chosen_objects(*decision, *mode, objects))
        }
        (
            MappingKind::PayMana {
                decision,
                auto_pay_available,
            },
            AnswerSpec::Mana(_),
        ) => Ok(MagicCommand::ChoosePayment {
            decision_id: decision.id,
            decision_revision: decision.revision,
            choice: if *auto_pay_available {
                ManaPaymentChoice::auto_pay()
            } else {
                ManaPaymentChoice::Cancel
            },
        }),
        (
            MappingKind::Attackers {
                handle_to_obj,
                default_defender,
            },
            AnswerSpec::Attackers { attacks, bands: _ },
        ) => attackers(handle_to_obj, *default_defender, attacks),
        (MappingKind::Blockers { handle_to_obj }, AnswerSpec::Blockers { blocks }) => {
            blockers(handle_to_obj, blocks)
        }
        (
            MappingKind::TriggerOrder {
                decision,
                by_choice,
            },
            AnswerSpec::Order { choice_ids },
        ) => {
            let mut order = look_up(by_choice, choice_ids, "trigger choice_id")?;
            // The wire names first what resolves first; the engine takes the
            // triggers in the order they go on the stack.
            order.reverse();
            Ok(MagicCommand::ChooseTriggerOrder {
                decision_id: decision.id,
                decision_revision: decision.revision,
                order,
            })
        }
        (
            MappingKind::Discrete(_)
            | MappingKind::Targets { .. }
            | MappingKind::Objects { .. }
            | MappingKind::PayMana { .. }
            | MappingKind::Attackers { .. }
            | MappingKind::Blockers { .. }
            | MappingKind::TriggerOrder { .. },
            AnswerSpec::Choose { .. }
            | AnswerSpec::Modes { .. }
            | AnswerSpec::Numbers { .. }
            | AnswerSpec::Targets { .. }
            | AnswerSpec::Amounts { .. }
            | AnswerSpec::Mana(_)
            | AnswerSpec::Objects { .. }
            | AnswerSpec::Arrange { .. }
            | AnswerSpec::Order { .. }
            | AnswerSpec::Attackers { .. }
            | AnswerSpec::Blockers { .. }
            | AnswerSpec::CombatDamage { .. }
            | AnswerSpec::Value { .. }
            | AnswerSpec::MatchControl { .. },
        ) => Err(Refusal::new(
            RejectionReasonCode::MismatchedPayloadKind,
            "answer payload does not match prompt spec",
        )),
    }
}

fn look_up<T: Copy>(
    by_choice: &BTreeMap<ChoiceId, T>,
    choices: &[ChoiceId],
    what: &str,
) -> Result<Vec<T>, Refusal> {
    choices
        .iter()
        .map(|choice| {
            by_choice
                .get(choice)
                .copied()
                .ok_or_else(|| Refusal::unknown(what, &choice.0))
        })
        .collect()
}

fn targets(
    decision: DecisionRef,
    slots: &[TargetSlotMapping],
    picks: &[TargetSlotPick],
) -> Result<MagicCommand, Refusal> {
    let mut groups = Vec::with_capacity(slots.len());
    for (index, slot) in slots.iter().enumerate() {
        let chosen = picks
            .iter()
            .find(|pick| usize::from(pick.slot_id) == index)
            .map_or(Ok(Vec::new()), |pick| {
                look_up(&slot.by_choice, &pick.picks, "target choice_id")
            })?;
        if !(slot.min..=slot.max).contains(&chosen.len()) {
            return Err(Refusal::count(
                &format!("slot {index}"),
                slot.min,
                slot.max,
                chosen.len(),
            ));
        }
        groups.push(build_target_selection(slot, chosen));
    }
    Ok(MagicCommand::ChooseTargets {
        decision_id: decision.id,
        decision_revision: decision.revision,
        groups,
    })
}

fn chosen_objects(
    decision: DecisionRef,
    mode: ObjectSelectionMode,
    objects: Vec<ObjectId>,
) -> MagicCommand {
    let (decision_id, decision_revision) = (decision.id, decision.revision);
    match mode {
        ObjectSelectionMode::Group => MagicCommand::ChooseObjectGroup {
            decision_id,
            decision_revision,
            objects,
        },
        ObjectSelectionMode::SingleChoice { sentinel } => {
            match objects.first().copied().or(sentinel) {
                Some(object) => MagicCommand::ChooseObject {
                    decision_id,
                    decision_revision,
                    object,
                },
                None => MagicCommand::DecisionCancellation {
                    decision_id,
                    decision_revision,
                },
            }
        }
    }
}

fn attackers(
    objects: &BTreeMap<ObjHandle, ObjectId>,
    default_defender: PlayerId,
    picks: &[AttackPick],
) -> Result<MagicCommand, Refusal> {
    let mut attackers = Vec::with_capacity(picks.len());
    let mut attacker_defenders = Vec::with_capacity(picks.len());
    for pick in picks {
        let &object = objects
            .get(&pick.attacker)
            .ok_or_else(|| Refusal::unknown("attacker handle", &pick.attacker))?;
        let defender = build_attacker_defender(object, pick.target, objects).ok_or_else(|| {
            Refusal::new(
                RejectionReasonCode::UnknownChoiceOrHandle,
                "unknown attack target handle",
            )
        })?;
        attackers.push(object);
        attacker_defenders.push(defender);
    }
    Ok(MagicCommand::DeclareAttackers {
        attacker_defenders,
        attackers,
        defender: default_defender,
        bands: Vec::new(),
    })
}

fn blockers(
    objects: &BTreeMap<ObjHandle, ObjectId>,
    picks: &[BlockPick],
) -> Result<MagicCommand, Refusal> {
    let mut blocks = Vec::new();
    for pick in picks {
        let &blocker = objects
            .get(&pick.blocker)
            .ok_or_else(|| Refusal::unknown("blocker handle", &pick.blocker))?;
        for handle in &pick.attackers {
            let &attacker = objects
                .get(handle)
                .ok_or_else(|| Refusal::unknown("attacker handle", handle))?;
            blocks.push(BlockAssignment { blocker, attacker });
        }
    }
    Ok(MagicCommand::DeclareBlockers { blocks })
}
