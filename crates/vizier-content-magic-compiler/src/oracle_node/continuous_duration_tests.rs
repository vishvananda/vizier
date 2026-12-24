use super::*;

#[test]
fn next_turn_does_not_substitute_another_player_or_deadline() {
    for duration in [
        ir::Duration::UntilNextTurn(ir::PlayerRef::Active),
        ir::Duration::UntilEndOfNextTurn(ir::PlayerRef::Active),
        ir::Duration::ThroughNextTurn,
    ] {
        let mut lowering = Lowering::default();
        assert!(lower_duration(&mut lowering, &duration, Some(Resolution::Spell)).is_err());
        assert_eq!(lowering.into_refusals().len(), 1);
    }
}

#[test]
fn next_upkeep_requires_the_effect_controller() {
    let duration = |players| ir::Duration::UntilNext {
        players,
        point: ir::TurnPoint::UpkeepBegins,
    };
    let expected = DurationKind::UntilNextStep {
        player: vizier_rules::DurationPlayer::EffectController,
        step: vizier_rules::DurationStep::Upkeep,
    };
    assert_eq!(
        lower_duration(
            &mut Lowering::default(),
            &duration(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
            Some(Resolution::Triggered)
        )
        .unwrap(),
        expected
    );
    assert!(
        lower_duration(
            &mut Lowering::default(),
            &duration(ir::PlayerSet::One(ir::PlayerRef::Active)),
            Some(Resolution::Triggered)
        )
        .is_err()
    );
}

#[test]
fn next_controller_untap_snapshots_a_battlefield_set() {
    use oracle_ir_grammar::model::mtg_types::CardType;
    let affected = ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::CardType(CardType::Creature),
    });
    let source = ir::ObjectRef::Source;
    let duration = ir::Duration::DuringControllersNextUntapStep;
    let evaluation = ir::EffectEvaluation::Snapshot;
    let changes = vec![ir::Change::Rule(ir::RuleChange::UntapStep {
        behavior: ir::UntapBehavior::Skip,
        players: ir::PlayerSet::One(ir::PlayerRef::ControllerOf(Box::new(
            ir::ObjectRef::Affected,
        ))),
    })];
    let operation = ir::Operation::CreateContinuousEffect {
        source: source.clone(),
        affected: affected.clone(),
        changes: changes.clone(),
        duration: duration.clone(),
        evaluation: evaluation.clone(),
    };
    let effect = Effect {
        source: &source,
        affected: &affected,
        changes: &changes,
        duration: &duration,
        evaluation: &evaluation,
    };
    let mut scope = Scope::default();
    skip_next_untap(&mut Lowering::default(), &mut scope, &operation, &effect).unwrap();
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert!(program.operations.iter().any(|op| matches!(op, Operation::ForEach { operations, .. }
        if operations.iter().any(|op| matches!(op, Operation::ApplyAction { kind: ActionKind::RestrictObjectUntap, .. })))));
    let live = ir::EffectEvaluation::LiveObjects;
    let effect = Effect {
        evaluation: &live,
        ..effect
    };
    assert!(
        skip_next_untap(
            &mut Lowering::default(),
            &mut Scope::default(),
            &operation,
            &effect
        )
        .is_err()
    );
}

#[test]
fn tapped_interval_requires_an_activated_contribution_and_its_source() {
    let duration = |object, filter| ir::Duration::WhileMatches { object, filter };
    for (binding, object, filter) in [
        (None, ir::ObjectRef::Source, ir::ObjectFilter::Tapped),
        (
            Some(Resolution::Spell),
            ir::ObjectRef::Source,
            ir::ObjectFilter::Tapped,
        ),
        (
            Some(Resolution::Activated),
            ir::ObjectRef::Affected,
            ir::ObjectFilter::Tapped,
        ),
        (
            Some(Resolution::Activated),
            ir::ObjectRef::Source,
            ir::ObjectFilter::Token,
        ),
    ] {
        let mut lowering = Lowering::default();
        assert!(lower_duration(&mut lowering, &duration(object, filter), binding).is_err());
        assert_eq!(lowering.into_refusals().len(), 1);
    }
}

#[test]
fn control_interval_does_not_substitute_its_subject_or_controller() {
    let duration = |player, object| ir::Duration::WhileControlled { player, object };
    for (player, object) in [
        (ir::PlayerRef::Active, ir::ObjectRef::Source),
        (ir::PlayerRef::AbilityController, ir::ObjectRef::Affected),
    ] {
        let mut lowering = Lowering::default();
        assert!(
            lower_duration(
                &mut lowering,
                &duration(player, object),
                Some(Resolution::Triggered)
            )
            .is_err()
        );
        assert_eq!(lowering.into_refusals().len(), 1);
    }
}

#[test]
fn a_duration_that_the_engine_cannot_hold_names_the_gap() {
    for (duration, gap) in [
        (
            ir::Duration::ThroughNextTurn,
            "duration that ends at another point of a turn",
        ),
        (
            ir::Duration::UntilNextTurn(ir::PlayerRef::Active),
            "duration that ends on another player's turn",
        ),
        (
            ir::Duration::WhileMatches {
                object: ir::ObjectRef::Affected,
                filter: ir::ObjectFilter::Tapped,
            },
            "tap interval that outlives its source",
        ),
    ] {
        let mut lowering = Lowering::default();
        assert!(lower_duration(&mut lowering, &duration, Some(Resolution::Activated)).is_err());
        let refusals = format!("{:?}", lowering.into_refusals());
        assert!(refusals.contains(gap), "{refusals}");
    }
}
