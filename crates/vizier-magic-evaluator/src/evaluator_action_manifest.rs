#[path = "evaluator_action_cloak.rs"]
mod cloak;
use super::{
    ActionKind, CoreActionEffect, EvaluationError, ProgramEffect, Register, RegisterFile,
    object_set_value, player_value,
};

pub(super) fn evaluate(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    if kind == ActionKind::Cloak {
        return cloak::evaluate(inputs, registers, item_bound, effects);
    }
    if kind == ActionKind::ManifestFromInspectedLibraryTop {
        return evaluate_dread(inputs, registers, item_bound, effects);
    }
    if kind == ActionKind::CompleteManifestDread {
        let [players, chosen] = inputs else {
            return Err(EvaluationError::UnsupportedAction(kind));
        };
        let players = super::player_set_value(registers, players.index)?;
        let chosen = object_set_value(registers, chosen.index)?;
        let actual = players.len().max(chosen.len());
        if actual > usize::from(item_bound) {
            return Err(EvaluationError::SelectionBoundExceeded {
                actual,
                maximum: item_bound,
            });
        }
        effects.push(ProgramEffect::CoreAction(
            CoreActionEffect::CompleteManifestDread {
                players: players.to_vec(),
                chosen: chosen.to_vec(),
            },
        ));
        return Ok(());
    }
    let [objects, controller, ref entry @ ..] = *inputs else {
        return Err(EvaluationError::UnsupportedAction(kind));
    };
    // Without a profile the cards are manifested.
    let (entry, under_owner) = match *entry {
        [profile, tapped, owner] => (
            Some((profile, tapped)),
            super::bool_value(registers, owner.index)?,
        ),
        [profile, tapped] => (Some((profile, tapped)), false),
        [] => (None, false),
        [..] => return Err(EvaluationError::UnsupportedAction(kind)),
    };
    let (rule, tapped) = match entry {
        None => (crate::payloads::MANIFEST_FACE_DOWN, false),
        Some((profile, tapped)) => (
            crate::payloads::manifest_entry_profile(super::int_value(registers, profile.index)?)
                .ok_or(EvaluationError::UnsupportedAction(kind))?,
            super::bool_value(registers, tapped.index)?,
        ),
    };
    let objects = object_set_value(registers, objects.index)?;
    if objects.len() > usize::from(item_bound) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: objects.len(),
            maximum: item_bound,
        });
    }
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::ManifestCards {
        rule,
        objects: objects.to_vec(),
        controller: player_value(registers, controller.index)?,
        tapped,
        under_owner,
    }));
    Ok(())
}

pub(super) fn evaluate_dread(
    inputs: &[Register],
    registers: &RegisterFile,
    bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::ManifestFromInspectedLibraryTop,
        ));
    };
    if bound != 2 {
        return Err(EvaluationError::InvalidActionCount(i64::from(bound)));
    }
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::ManifestFromInspectedLibraryTop {
            player: player_value(registers, player.index)?,
        },
    ));
    Ok(())
}

#[cfg(any(test, feature = "test-support"))]
pub mod tests {
    use std::collections::BTreeSet;

    use vizier_core::{ObjectId, PlayerId};
    use vizier_rules::{
        ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
        Register, RulesetBuilder, ValueType,
    };

    use super::super::super::{RuntimeValue, evaluate};
    use super::super::{CoreActionEffect, ProgramEffect};
    use crate::state::ObjectReference;
    use crate::test_queries::NoQueries;

    pub fn manifest_action_preserves_selected_cards_and_controller() {
        let objects = Register::new(0, ValueType::ObjectSet);
        let controller = Register::new(1, ValueType::Player);
        let program = Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![objects, controller],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::CoreAction(ActionKind::ManifestCards),
                Capability::ZoneMoveProposal,
            ]),
            operations: vec![
                Operation::ApplyAction {
                    kind: ActionKind::ManifestCards,
                    inputs: vec![objects, controller],
                    continuation_slot: None,
                    item_bound: 2,
                },
                Operation::Return,
            ],
        };
        let mut builder = RulesetBuilder::default();
        for capability in &program.required_capabilities {
            builder.provide_capability(*capability);
        }
        let ruleset = builder.freeze().expect("ruleset");
        let cards = vec![
            ObjectReference::Live(ObjectId::from_parts(31, 1)),
            ObjectReference::Live(ObjectId::from_parts(32, 1)),
        ];
        let controller = PlayerId(2);
        assert_eq!(
            evaluate(
                &NoQueries,
                &ruleset,
                &program,
                vec![
                    RuntimeValue::ObjectSet(cards.clone()),
                    RuntimeValue::Player(controller)
                ],
            ),
            Ok(vec![ProgramEffect::CoreAction(
                CoreActionEffect::ManifestCards {
                    tapped: false,
                    under_owner: false,
                    rule: crate::payloads::MANIFEST_FACE_DOWN,
                    objects: cards,
                    controller,
                }
            )])
        );
    }
}
