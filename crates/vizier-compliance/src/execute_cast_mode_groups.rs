use std::collections::BTreeSet;

use vizier_magic::{MagicCommand, PendingModeDecision, state::ModeId};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use crate::ComplianceError;

pub(super) fn next_response(
    choices: Option<&proto::ChoiceSet>,
    used_groups: &BTreeSet<u32>,
    decision: &PendingModeDecision,
) -> Result<Option<(u32, MagicCommand)>, ComplianceError> {
    let groups = choices.map_or(&[][..], |choices| choices.mode_groups.as_slice());
    let occurrences = groups
        .iter()
        .map(|group| group.occurrence)
        .collect::<BTreeSet<_>>();
    if occurrences.len() != groups.len() {
        return Err(ComplianceError::invalid(
            "duplicate modal cast group occurrence",
        ));
    }
    let Some(group) = groups
        .iter()
        .filter(|group| !used_groups.contains(&group.occurrence))
        .min_by_key(|group| group.occurrence)
    else {
        return Err(ComplianceError::invalid(
            "modal cast requires exactly one mode group per decision",
        ));
    };

    let modes = group
        .modes
        .iter()
        .map(|mode| match mode.kind {
            Some(proto::mode_ref::Kind::Ordinal(ordinal)) if ordinal != 0 => Ok(ModeId(ordinal)),
            _ => Err(ComplianceError::unsupported(
                "modal cast currently requires numeric mode ordinals",
            )),
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(decision
        .choose_modes(modes)
        .map(|command| (group.occurrence, command)))
}

#[cfg(test)]
pub(crate) fn assert_sequential_cast_modes_consume_distinct_groups() {
    use super::*;
    use vizier_core::{DecisionId, ObjectId, PlayerId, StateRevision};

    fn group(occurrence: u32, ordinals: &[u32]) -> proto::ModeGroupChoice {
        proto::ModeGroupChoice {
            occurrence,
            modes: ordinals
                .iter()
                .map(|ordinal| proto::ModeRef {
                    kind: Some(proto::mode_ref::Kind::Ordinal(*ordinal)),
                })
                .collect(),
        }
    }

    fn decision(minimum: u32, maximum: u32) -> PendingModeDecision {
        PendingModeDecision {
            budget: None,
            allow_repetition: false,
            id: DecisionId(1),
            player: PlayerId(1),
            authority: PlayerId(1),
            spell: ObjectId::from_parts(0, 1),
            expected_revision: StateRevision(1),
            minimum,
            maximum,
            modes: vec![ModeId(1), ModeId(2)],
        }
    }

    assert_engine_faults_are_not_mode_refusals();
    let choices = proto::ChoiceSet {
        mode_groups: vec![group(1, &[2]), group(2, &[1, 2])],
        ..Default::default()
    };
    let mut used = BTreeSet::new();

    let (sneak_group, _) = next_response(Some(&choices), &used, &decision(1, 1))
        .expect("sneak response parses")
        .expect("sneak response is available");
    assert_eq!(sneak_group, 1);
    used.insert(sneak_group);

    let (spell_group, _) = next_response(Some(&choices), &used, &decision(1, 2))
        .expect("spell response parses")
        .expect("spell response is available");
    assert_eq!(spell_group, 2);

    // Occurrences identify decisions, regardless of declaration order. An
    // invalid first response must never be repaired by trying a later group.
    let reversed = proto::ChoiceSet {
        mode_groups: vec![group(2, &[1, 2]), group(1, &[2])],
        ..Default::default()
    };
    assert_eq!(
        next_response(Some(&reversed), &BTreeSet::new(), &decision(1, 1))
            .unwrap()
            .unwrap()
            .0,
        1
    );
    let wrong_first = proto::ChoiceSet {
        mode_groups: vec![group(1, &[1, 2]), group(2, &[2])],
        ..Default::default()
    };
    assert!(
        next_response(Some(&wrong_first), &BTreeSet::new(), &decision(1, 1))
            .unwrap()
            .is_none()
    );
    let duplicate = proto::ChoiceSet {
        mode_groups: vec![group(1, &[2]), group(1, &[1])],
        ..Default::default()
    };
    assert!(next_response(Some(&duplicate), &BTreeSet::new(), &decision(1, 1)).is_err());
}

#[cfg(test)]
fn assert_engine_faults_are_not_mode_refusals() {
    use vizier_core::{ClientCommandId, PlayerId};
    use vizier_magic::{EngineFault, MagicOutcome, PendingWork, state::BoundaryStage};

    let parsed = crate::parse_input(
        include_str!("testdata/sneak-modal-alternative-original.mtg"),
        "faulted-modal.mtg",
    )
    .unwrap();
    let pack = crate::CasePackCompiler::for_named_cards(&[
        "Plains", "Island", "Swamp", "Mountain", "Forest",
    ])
    .unwrap()
    .compile_fixture(&parsed)
    .unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let mut fixture = crate::build_fixture(&input, pack).unwrap();
    let mut driver = super::Driver::new(fixture.players.clone(), std::collections::BTreeMap::new());
    let choices = proto::ChoiceSet {
        mode_groups: vec![proto::ModeGroupChoice {
            occurrence: 1,
            modes: Vec::new(),
        }],
        ..Default::default()
    };
    for outcome in [
        MagicOutcome::Faulted(EngineFault::DecisionRouting),
        MagicOutcome::WorkYield(PendingWork {
            stage: BoundaryStage::StateBasedActions,
            completed_iterations: 1,
            completed_slices: 1,
        }),
    ] {
        let Err(error) = driver.cast_modes(
            &mut fixture.engine,
            PlayerId(1),
            ClientCommandId(1),
            Some(&choices),
            outcome,
        ) else {
            panic!("an engine failure must not become a rules refusal");
        };
        assert_eq!(error.kind(), crate::ComplianceErrorKind::EngineFault);
    }
}
