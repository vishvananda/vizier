//! Real production requests/commands, independent of profile admission.
use crate::state::ZoneKind;
use crate::{CardPack, CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

#[test]
fn generic_numeric_choices_match_projection_and_resume_real_fireball() {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/generic-decisions.jsonl"
    )));
    let pack = pack.unwrap();
    let mountain = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .unwrap();
    let fireball = pack
        .id_for_oracle("aa7714b0-2bfb-458a-8ebf-37ec2c53383e")
        .unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([83; 16]),
        [14; 32],
        pack,
        [
            (PlayerId(1), vec![mountain, fireball]),
            (PlayerId(2), vec![mountain; 2]),
        ],
        2,
    )
    .unwrap();
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))));
    let source = *hand
        .iter()
        .find(|object| engine.card_definition(**object) == Some(fireball))
        .unwrap();
    let land = *hand
        .iter()
        .find(|object| engine.card_definition(**object) == Some(mountain))
        .unwrap();
    let mut meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(1),
        actor: ActorId(1),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    };
    assert!(matches!(
        engine.submit(meta, MagicCommand::PlayLand { object: land }),
        MagicOutcome::Committed(_)
    ));
    meta.command_id = ClientCommandId(2);
    meta.base_revision = engine.state.revision;
    let outcome = engine.submit(meta, MagicCommand::CastSpell { object: source });
    let MagicOutcome::SuspendedVariables(pending) = outcome else {
        panic!("X choice: {outcome:?}");
    };
    let view = engine.project(PlayerId(1));
    let visible = view.variable.as_ref().unwrap();
    let assignments = pending.bounded_assignments(4).unwrap();
    assert_eq!(visible.bounded_assignments(4).unwrap(), assignments);
    assert!(!assignments.choices.is_empty());
    let commands = view.bounded_choice_commands(5).unwrap();
    assert!(matches!(
        commands.choices[0],
        MagicCommand::DecisionCancellation { .. }
    ));
    assert_eq!(commands.complete, assignments.complete);
    let cancellation_only = view.bounded_choice_commands(1).unwrap();
    assert!(cancellation_only.choices.len() == 1 && !cancellation_only.complete);
    let zero = view.bounded_choice_commands(0).unwrap();
    assert!(zero.choices.is_empty() && !zero.complete);
    let mut foreign = view.clone();
    foreign.viewer = PlayerId(2);
    assert!(foreign.bounded_choice_commands(5).is_err());
    let before = engine.serialization_record();
    for command in commands.choices {
        let mut child = engine.clone();
        assert!(matches!(
            child.submit(meta, command),
            MagicOutcome::DecisionAborted | MagicOutcome::Suspended(_)
        ));
    }
    for variables in assignments.choices {
        let mut child = engine.clone();
        let outcome = child.submit(
            meta,
            MagicCommand::ChooseVariables {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                variables,
            },
        );
        let MagicOutcome::Suspended(targets) = outcome else {
            panic!("target request: {outcome:?}");
        };
        check_targets(&child, meta, &targets);
        let next = child.project(PlayerId(1));
        assert!(next.variable.is_none());
        assert_eq!(
            next.bounded_choice_commands(5),
            Err(crate::DecisionEnumerationError::UnsupportedDecision)
        );
    }
    assert_eq!(engine.serialization_record(), before);
}

fn check_targets(
    engine: &MagicEngine,
    meta: MagicCommandMeta,
    pending: &crate::PendingTargetDecision,
) {
    let view = engine.project(PlayerId(1));
    let visible = view.decision.as_ref().unwrap();
    let native = pending.bounded_undivided_selections(1024).unwrap();
    let projected = visible.bounded_undivided_selections(1024).unwrap();
    assert!(native.complete && projected.complete);
    assert_eq!(native.choices.len(), projected.choices.len());
    assert!(
        native
            .choices
            .iter()
            .any(|groups| groups.iter().all(|group| group.targets.is_empty()))
    );
    let before = engine.serialization_record();
    for (groups, visible_groups) in native.choices.into_iter().zip(projected.choices) {
        assert!(crate::game::target_selection::validate(&pending.groups, &groups).is_some());
        for ((group, visible_group), request) in
            groups.iter().zip(&visible_groups).zip(&visible.groups)
        {
            assert_eq!(group.group_id, visible_group.group_id);
            assert_eq!(visible_group.occurrence_id, request.occurrence_id);
            let expected: Vec<_> = group
                .targets
                .iter()
                .map(|target| match target {
                    crate::Target::Player(player) => crate::VisibleTarget::Player(*player),
                    crate::Target::Object(_) => panic!("fixture targets players only"),
                })
                .collect();
            assert_eq!(visible_group.targets, expected);
        }
        let mut child = engine.clone();
        let outcome = child.submit(
            meta,
            MagicCommand::ChooseTargets {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                groups,
            },
        );
        assert!(
            matches!(outcome, MagicOutcome::SuspendedPayment(_)),
            "{outcome:?}"
        );
    }
    assert_eq!(engine.serialization_record(), before);
}
