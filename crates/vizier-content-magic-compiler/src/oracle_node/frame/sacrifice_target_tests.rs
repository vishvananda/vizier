use super::{Resolution, Scope, supports_payment_targets};
use crate::{
    ResolutionSacrificeChooser, ResolutionSacrificeOutcome, ResolutionSacrificeSpec,
    TargetSpecPredicate, TriggerPlayer,
};
use vizier_rules::{Register, ValueType};

#[test]
fn optional_controller_sacrifice_keeps_one_announced_player() {
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        controller_sacrifice: Some(Box::new(ResolutionSacrificeSpec {
            unless_opponent_counters: None,
            predicate: TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Artifact]),
            controller: TriggerPlayer::AbilityController,
            chooser: ResolutionSacrificeChooser::Controller,
            exclude_source: false,
            source_only: false,
            minimum: 0,
            effect_on: ResolutionSacrificeOutcome::DeclinedOrUnavailable,
        })),
        ..Scope::default()
    };
    scope
        .bindings
        .bind_target(0, 0, Register::new(0, ValueType::Player), false);
    let mut targets = [crate::ability_spec::one(
        TargetSpecPredicate::OpponentPlayer,
    )];
    assert!(supports_payment_targets(&scope, &targets));
    targets[0].minimum = 0;
    assert!(!supports_payment_targets(&scope, &targets));
    targets[0].minimum = 1;
    targets[0].maximum = 2;
    assert!(!supports_payment_targets(&scope, &targets));
    targets[0].maximum = 1;
    scope.controller_sacrifice.as_mut().unwrap().minimum = 1;
    assert!(!supports_payment_targets(&scope, &targets));
    scope.controller_sacrifice.as_mut().unwrap().minimum = 0;
    scope.controller_sacrifice.as_mut().unwrap().controller = TriggerPlayer::ActivePlayer;
    assert!(!supports_payment_targets(&scope, &targets));
    scope.controller_sacrifice.as_mut().unwrap().controller = TriggerPlayer::AbilityController;
    scope.controller_sacrifice.as_mut().unwrap().effect_on = ResolutionSacrificeOutcome::Sacrificed;
    assert!(!supports_payment_targets(&scope, &targets));
    scope.controller_sacrifice.as_mut().unwrap().effect_on =
        ResolutionSacrificeOutcome::DeclinedOrUnavailable;
    scope
        .bindings
        .bind_target(0, 0, Register::new(0, ValueType::Target), true);
    assert!(!supports_payment_targets(&scope, &targets));
}
