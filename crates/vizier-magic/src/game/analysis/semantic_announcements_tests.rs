use super::*;
use vizier_core::PlayerId;

fn fixture() -> (StackChoices, SemanticObjectReferences) {
    let choices = StackChoices {
        offered: None,
        sneak: None,
        gift: crate::state::GiftPromise::Unannounced,
        held_as_cast: false,
        cast_outside_sorcery_timing: crate::state::CastTiming::Sorcery,
        times_kicked: 1,
        second_kicker: crate::state::SecondKickerPayment::default(),
        bargained: true.into(),
        casualty_paid: false.into(),
        offspring: crate::state::OffspringCost::Paid,
        teamwork_paid: true.into(),
        waiver_declined: false,
        buyback_paid: true,
        evoked: true,
        web_slinging: false,
        surged: false.into(),
        emerged: false.into(),
        warped: crate::state::WarpCost::Unpaid,
        blitzed: crate::state::BlitzCost::Unpaid,
        dashed: crate::state::DashCost::Unpaid,
        freerunning: crate::state::FreerunningCost::Unpaid,
        prowl: crate::state::ProwlCost::Unpaid,
        spectacle: crate::state::SpectacleCost::Unpaid,
        modes: vec![ModeId(3), ModeId(1)],
        empty_modes_selected: false,
        variables: BTreeMap::from([(VariableId(2), 0.into()), (VariableId(7), i64::MAX.into())]),
        target_groups: vec![
            TargetGroup {
                occurrence: TargetOccurrenceId(900),
                restriction: TargetSpecId(4),
                targets: vec![
                    TargetRef::Player(PlayerId(1)),
                    TargetRef::Player(PlayerId(2)),
                ],
            },
            TargetGroup {
                occurrence: TargetOccurrenceId(400),
                restriction: TargetSpecId(9),
                targets: vec![TargetRef::Player(PlayerId(1))],
            },
        ],
        divisions: vec![
            DivisionAssignment {
                occurrence: TargetOccurrenceId(400),
                target_index: 0,
                amount: 7.into(),
            },
            DivisionAssignment {
                occurrence: TargetOccurrenceId(900),
                target_index: 1,
                amount: 0.into(),
            },
        ],
        ordered_objects: Vec::new(),
        extras: None,
    };
    let references = SemanticObjectReferences {
        source_control_epoch: None,
        spell_is_copy: false,
        sneak_defender: None,
        source: None,
        choices: None,
        paid_cost: None,
        activated: None,
        triggered: None,
        inherent: None,
        target_groups: vec![
            vec![
                SemanticReferenceTarget::Player(PlayerId(1)),
                SemanticReferenceTarget::Player(PlayerId(2)),
            ],
            vec![SemanticReferenceTarget::Player(PlayerId(1))],
        ],
        ordered: Vec::new(),
    };
    (choices, references)
}

fn local(target: &SemanticReferenceTarget) -> Result<TargetRef, SimulationError> {
    match *target {
        SemanticReferenceTarget::Player(player) => Ok(TargetRef::Player(player)),
        SemanticReferenceTarget::Object(_)
        | SemanticReferenceTarget::Team(_)
        | SemanticReferenceTarget::DepartedAbility => Err(SimulationError::IncompleteKnowledge),
    }
}

/// This fixture carries no selected object, so binding one never happens.
fn no_object(
    _reference: &crate::game::analysis::SemanticObjectReference,
) -> Result<crate::state::ObjectReference, SimulationError> {
    Err(SimulationError::IncompleteKnowledge)
}

#[test]
fn announcement_choices_preserve_values_and_rebind_group_divisions() {
    let (choices, references) = fixture();
    let facts = export(&choices, true, |_| Err(SimulationError::InvalidObservation)).unwrap();
    let rebuilt = facts.reconstruct(&references, local, no_object).unwrap();
    assert_eq!(rebuilt.times_kicked, choices.times_kicked);
    assert_eq!(rebuilt.bargained, choices.bargained);
    assert_eq!(rebuilt.teamwork_paid, choices.teamwork_paid);
    assert_eq!(rebuilt.buyback_paid, choices.buyback_paid);
    assert_eq!(rebuilt.evoked, choices.evoked);
    assert_eq!(rebuilt.offspring, choices.offspring);
    assert_eq!(rebuilt.warped, choices.warped);
    assert_eq!(rebuilt.modes, choices.modes);
    assert_eq!(rebuilt.variables, choices.variables);
    assert_eq!(rebuilt.target_groups[0].restriction, TargetSpecId(4));
    assert_eq!(
        rebuilt.target_groups[1].targets,
        choices.target_groups[1].targets
    );
    assert_eq!(
        rebuilt.divisions[0].occurrence,
        rebuilt.target_groups[1].occurrence
    );
    assert_eq!(
        rebuilt.divisions[1].occurrence,
        rebuilt.target_groups[0].occurrence
    );
    assert_ne!(
        rebuilt.divisions[0].occurrence,
        choices.divisions[0].occurrence
    );
    assert_eq!(
        export(&rebuilt, true, |_| Err(SimulationError::InvalidObservation)).unwrap(),
        facts
    );
    let mut twin = choices;
    twin.target_groups[0].occurrence = TargetOccurrenceId(123);
    twin.target_groups[1].occurrence = TargetOccurrenceId(456);
    twin.divisions[0].occurrence = TargetOccurrenceId(456);
    twin.divisions[1].occurrence = TargetOccurrenceId(123);
    assert_eq!(
        export(&twin, true, |_| Err(SimulationError::InvalidObservation)).unwrap(),
        facts
    );
}

#[test]
fn announcement_choices_reject_missing_duplicate_and_negative_divisions() {
    let (choices, references) = fixture();
    let facts = export(&choices, true, |_| Err(SimulationError::InvalidObservation)).unwrap();
    for division in [
        SemanticDivision {
            group: 2,
            target: 0,
            amount: 0.into(),
        },
        SemanticDivision {
            group: 0,
            target: 2,
            amount: 0.into(),
        },
        SemanticDivision {
            group: 0,
            target: 0,
            amount: (-1).into(),
        },
        facts.divisions[0],
    ] {
        let mut invalid = facts.clone();
        invalid.divisions.push(division);
        assert!(invalid.reconstruct(&references, local, no_object).is_err());
    }
    let mut invalid = facts.clone();
    invalid.variables.push(invalid.variables[0]);
    assert!(invalid.reconstruct(&references, local, no_object).is_err());
    let mut invalid = choices;
    invalid.divisions.push(invalid.divisions[0]);
    assert!(export(&invalid, true, |_| Err(SimulationError::InvalidObservation)).is_err());
    assert!(
        facts
            .reconstruct(
                &references,
                |_| Err(SimulationError::IncompleteKnowledge),
                no_object,
            )
            .is_err()
    );
}

#[test]
fn ordered_announcement_selections_rebind_exact_incarnations_and_reject_missing_facts() {
    use crate::game::analysis::{AnalysisHandle, SemanticObjectReference, SemanticSnapshotHandle};
    use crate::state::{LastKnownId, ObjectReference};
    use vizier_core::ObjectId;

    let (choices, mut references) = fixture();
    let facts = export(&choices, true, |_| Err(SimulationError::InvalidObservation)).unwrap();
    let live = SemanticObjectReference::Present(AnalysisHandle(1));
    let departed = SemanticObjectReference::Snapshot(SemanticSnapshotHandle(2));
    references.ordered = vec![departed, live, departed]
        .into_iter()
        .map(SemanticReferenceTarget::Object)
        .collect();
    let bind = |reference: &SemanticObjectReference| match *reference {
        SemanticObjectReference::Present(handle) => {
            if handle == AnalysisHandle(1) {
                Ok(ObjectReference::Live(ObjectId::from_parts(9, 1)))
            } else {
                Err(SimulationError::IncompleteKnowledge)
            }
        }
        SemanticObjectReference::Snapshot(handle) => {
            if handle == SemanticSnapshotHandle(2) {
                Ok(ObjectReference::LastKnown(LastKnownId::from_index(17)))
            } else {
                Err(SimulationError::IncompleteKnowledge)
            }
        }
    };
    let rebuilt = facts.reconstruct(&references, local, bind).unwrap();
    assert_eq!(
        rebuilt.ordered_objects,
        vec![
            ObjectReference::LastKnown(LastKnownId::from_index(17)),
            ObjectReference::Live(ObjectId::from_parts(9, 1)),
            ObjectReference::LastKnown(LastKnownId::from_index(17)),
        ]
    );
    assert_eq!(rebuilt.target_groups.len(), choices.target_groups.len());
    assert!(matches!(
        export(&rebuilt, false, |_| Err(
            SimulationError::InvalidObservation
        )),
        Err(SimulationError::IncompleteKnowledge)
    ));
    assert!(matches!(
        facts.reconstruct(&references, local, no_object),
        Err(SimulationError::IncompleteKnowledge)
    ));
    references.ordered[0] = SemanticReferenceTarget::Player(PlayerId(1));
    assert!(matches!(
        facts.reconstruct(&references, local, bind),
        Err(SimulationError::InvalidObservation)
    ));
    references.ordered = vec![SemanticReferenceTarget::Object(live); 65];
    assert!(matches!(
        facts.reconstruct(
            &references,
            |_| panic!("bound before target binding"),
            |_| panic!("bound before object binding"),
        ),
        Err(SimulationError::WorkBudget)
    ));
}

#[test]
fn announcement_choices_enforce_bounds_before_binding_targets() {
    let (choices, references) = fixture();
    let facts = export(&choices, true, |_| Err(SimulationError::InvalidObservation)).unwrap();
    for index in 0..4 {
        let mut invalid = facts.clone();
        match index {
            0 => invalid.modes = vec![ModeId(0); 65],
            1 => invalid.variables = vec![(VariableId(0), 0.into()); 65],
            2 => invalid.restrictions = vec![TargetSpecId(0); 65],
            _ => invalid.divisions = vec![facts.divisions[0]; 65],
        }
        assert!(matches!(
            invalid.reconstruct(&references, |_| panic!("bound before callback"), no_object),
            Err(SimulationError::WorkBudget)
        ));
    }
    let empty = SemanticObjectReferences {
        source_control_epoch: None,
        spell_is_copy: false,
        sneak_defender: None,
        source: None,
        choices: None,
        paid_cost: None,
        activated: None,
        triggered: None,
        inherent: None,
        target_groups: Vec::new(),
        ordered: Vec::new(),
    };
    assert!(facts.reconstruct(&empty, local, no_object).is_err());
}

#[test]
fn activation_cost_selection_rebinds_the_pre_move_snapshot() {
    use crate::game::analysis::{AnalysisHandle, SemanticObjectReference, SemanticSnapshotHandle};
    use crate::state::{LastKnownId, ObjectReference};

    let (choices, mut references) = fixture();
    let facts = export(&choices, true, |_| Err(SimulationError::InvalidObservation)).unwrap();
    let snapshot = SemanticSnapshotHandle(2);
    let pre_move = ObjectReference::LastKnown(LastKnownId::from_index(17));
    let post_move = SemanticObjectReference::Present(AnalysisHandle(3));
    references.ordered = vec![SemanticReferenceTarget::Object(
        SemanticObjectReference::Snapshot(snapshot),
    )];

    let bind = |reference: &SemanticObjectReference| match *reference {
        SemanticObjectReference::Snapshot(handle) if handle == snapshot => Ok(pre_move.clone()),
        SemanticObjectReference::Present(_) | SemanticObjectReference::Snapshot(_) => {
            Err(SimulationError::IncompleteKnowledge)
        }
    };
    let rebuilt = facts.reconstruct(&references, local, bind).unwrap();
    assert_eq!(rebuilt.ordered_objects, vec![pre_move.clone()]);
    assert!(matches!(
        export(&rebuilt, false, |_| Err(
            SimulationError::InvalidObservation
        )),
        Err(SimulationError::IncompleteKnowledge)
    ));
    assert!(matches!(
        facts.reconstruct(&references, local, no_object),
        Err(SimulationError::IncompleteKnowledge)
    ));
    references.ordered[0] = SemanticReferenceTarget::Object(post_move);
    assert!(matches!(
        facts.reconstruct(&references, local, bind),
        Err(SimulationError::IncompleteKnowledge)
    ));
}
