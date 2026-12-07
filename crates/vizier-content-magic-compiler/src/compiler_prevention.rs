use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, ChosenSourceFilterKind,
    IR_VERSION, Operation, Program, ProgramKind, QueryKind, Register, ValueType,
};

use crate::ability_spec::{activated_effects, ordinary_activation};
use crate::{
    AbilityAst, DamagePreventionAmount, DamagePreventionRider, DamagePreventionSubject,
    DamageReplacementAmount, DamageReplacementOutcome, DamageSourceSpec, EffectPlayer,
    EffectRecipient, EffectSpec, ManaCostExpr, ManaSymbol, NumberExpr, NumberVariable,
    PermanentType, PreventedDamageKind, TargetSpecPredicate,
};

#[path = "compiler_prevention_attached_object.rs"]
mod attached_object;
#[path = "compiler_prevention_attached_redirection.rs"]
pub(crate) mod attached_redirection;
#[path = "compiler_prevention_chosen_source_target.rs"]
pub(crate) mod chosen_source_target;
#[path = "compiler_prevention_conditional.rs"]
mod conditional;
use conditional::lower_conditional_prevention;

pub(super) fn lower_composed_effects(spec: &crate::AbilitySpec) -> Option<Program> {
    if let Some(program) = crate::compiler_blocker_combat_prevention::lower_trigger(spec) {
        return Some(program);
    }
    if let Some(program) = lower_conditional_prevention(spec) {
        return Some(program);
    }
    if let Some(program) = lower_target_mana_value_prevention(spec) {
        return Some(program);
    }
    if !matches!(
        spec.effects.as_slice(),
        [
            EffectSpec::SetTapped {
                tapped: false,
                recipient: crate::EffectRecipient::Target,
            },
            EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
                amount: DamagePreventionAmount::All,
                subject: DamagePreventionSubject::ToAndBy(crate::EffectRecipient::Target),
                source: DamageSourceSpec::Any,
                kind: PreventedDamageKind::Combat,
                rider: DamagePreventionRider::None,
            }),
        ]
    ) {
        return None;
    }
    let target = Register::new(0, ValueType::Target);
    let untapped = Register::new(1, ValueType::Bool);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::SetObjectTapped),
            Capability::CoreAction(ActionKind::CreateObjectCombatDamagePrevention),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstBool {
                out: untapped,
                value: false,
            },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs: vec![target, untapped],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateObjectCombatDamagePrevention,
                inputs: vec![target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

pub(crate) fn owner_damage_shield(
    mana_cost: ManaCostExpr,
    taps_source: bool,
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    let mut activation = ordinary_activation(mana_cost, taps_source);
    activation.authority = crate::ActivationAuthority::SourceOwner;
    (
        activated_effects(
            activation,
            Vec::new(),
            vec![EffectSpec::Primitive(
                crate::EffectPrimitive::ReplaceDamage {
                    amount: DamageReplacementAmount::Next(NumberExpr::Constant(amount)),
                    recipient: EffectRecipient::Source,
                    source: DamageSourceSpec::Any,
                    outcome: DamageReplacementOutcome::RedirectTo(EffectPlayer::SourceOwner),
                },
            )],
            None,
        ),
        "activated.source_damage_redirection_to_owner",
        "damage.redirection.source_to_owner",
    )
}

pub(crate) fn target_mana_value_prevention(
    activation: crate::ActivationSpec,
) -> (AbilityAst, &'static str, &'static str) {
    (
        activated_effects(
            activation,
            vec![crate::ability_spec::one(
                TargetSpecPredicate::SourceControllerPermanentTypes(vec![PermanentType::Creature]),
            )],
            vec![
                EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
                    amount: DamagePreventionAmount::All,
                    subject: DamagePreventionSubject::All,
                    source: DamageSourceSpec::Target,
                    kind: PreventedDamageKind::Any,
                    rider: DamagePreventionRider::None,
                }),
                EffectSpec::Pump {
                    power: NumberExpr::Constant(0),
                    toughness: NumberExpr::Variable(NumberVariable::TargetManaValue),
                    recipient: EffectRecipient::Target,
                },
            ],
            Some(crate::EffectDuration::UntilEndOfTurn),
        ),
        "activated.target_mana_value_pump_prevention",
        "damage.prevention.target_source_controller_and_mana_value_pump",
    )
}

fn lower_target_mana_value_prevention(spec: &crate::AbilitySpec) -> Option<Program> {
    let [target_spec] = spec.targets.as_slice() else {
        return None;
    };
    if target_spec.minimum != 1
        || target_spec.maximum != 1
        || !target_spec.distinct
        || target_spec.predicate
            != TargetSpecPredicate::SourceControllerPermanentTypes(vec![PermanentType::Creature])
        || spec.duration != Some(crate::EffectDuration::UntilEndOfTurn)
        || !matches!(
            spec.effects.as_slice(),
            [
                EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
                    amount: DamagePreventionAmount::All,
                    subject: DamagePreventionSubject::All,
                    source: DamageSourceSpec::Target,
                    kind: PreventedDamageKind::Any,
                    rider: DamagePreventionRider::None,
                }),
                EffectSpec::Pump {
                    power: NumberExpr::Constant(0),
                    toughness: NumberExpr::Variable(NumberVariable::TargetManaValue),
                    recipient: EffectRecipient::Target,
                },
            ]
        )
    {
        return None;
    }
    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let mana_value = Register::new(2, ValueType::Int);
    let zero = Register::new(3, ValueType::Int);
    let duration = Register::new(4, ValueType::Duration);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, ability],
        captures: crate::compiler_continuous_captures::effect_captures(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::InstallObjectDamagePrevention),
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Query {
                out: mana_value,
                kind: QueryKind::TargetManaValue,
                inputs: vec![target],
            },
            Operation::ApplyAction {
                kind: ActionKind::InstallObjectDamagePrevention,
                inputs: vec![target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::Capture {
                capture_tag: crate::compiler_continuous_effect::TARGET_CAPTURE,
                value: target,
            },
            Operation::Capture {
                capture_tag: crate::compiler_continuous_effect::POWER_CAPTURE,
                value: zero,
            },
            Operation::Capture {
                capture_tag: crate::compiler_continuous_effect::TOUGHNESS_CAPTURE,
                value: mana_value,
            },
            Operation::ConstDuration {
                out: duration,
                value: vizier_rules::DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: vec![ability, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    if let Some(program) = crate::compiler_attacking_prevention::lower_effect(effect) {
        return Some(program);
    }
    if let Some(program) = crate::compiler_static_damage::lower_effect(effect) {
        return Some(program);
    }
    if matches!(
        effect,
        EffectSpec::ReplacementEffect(crate::ReplacementEffectSpec::CreatureDamageToController)
    ) {
        let player = Register::new(0, ValueType::Player);
        let ability = Register::new(1, ValueType::Ability);
        let marker = Register::new(2, ValueType::Int);
        let duration = Register::new(3, ValueType::Duration);
        return Some(Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![player, ability],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([Capability::CoreAction(
                ActionKind::CreateReplacementEffect,
            )]),
            operations: vec![
                Operation::ConstInt {
                    out: marker,
                    value: 18,
                },
                Operation::ConstDuration {
                    out: duration,
                    value: vizier_rules::DurationKind::UntilEndOfTurn,
                },
                Operation::ApplyAction {
                    kind: ActionKind::CreateReplacementEffect,
                    inputs: vec![ability, duration],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ],
        });
    }
    if let Some(program) = lower_fixed_damage_redirection(effect) {
        return Some(program);
    }
    if let Some(program) = crate::compiler_unblocked_redirection::lower_effect(effect) {
        return Some(program);
    }
    if matches!(
        effect,
        EffectSpec::Primitive(crate::EffectPrimitive::ReplaceDamage {
            amount: DamageReplacementAmount::All,
            recipient: EffectRecipient::Target,
            source: DamageSourceSpec::Chosen { color: None },
            outcome: DamageReplacementOutcome::RedirectTo(EffectPlayer::AbilityController),
        })
    ) {
        let target = Register::new(0, ValueType::Target);
        let program = Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![target],
            captures: Vec::new(),
            operations: vec![
                Operation::ValidateTarget {
                    target,
                    target_spec: 1,
                },
                Operation::ApplyAction {
                    kind: ActionKind::CreateChosenSourceDamageRedirection,
                    inputs: vec![target],
                    continuation_slot: Some(0),
                    item_bound: 1,
                },
                Operation::Return,
            ],
            required_capabilities: BTreeSet::from([
                Capability::TargetValidation,
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::CoreAction(ActionKind::CreateChosenSourceDamageRedirection),
            ]),
        };
        return Some(program);
    }
    if matches!(
        effect,
        EffectSpec::Primitive(crate::EffectPrimitive::ReplaceDamage {
            amount: DamageReplacementAmount::All,
            recipient: EffectRecipient::AbilityController,
            source: DamageSourceSpec::Chosen { color: None },
            outcome: DamageReplacementOutcome::RedirectToOpponentChosenTarget,
        })
    ) {
        let target = Register::new(0, ValueType::Target);
        return Some(Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![target],
            captures: vec![CaptureSpec {
                tag: vizier_content_magic::CHOSEN_SOURCE_DAMAGE_REDIRECTION_TARGET_CAPTURE,
                kind: CaptureKind::LockedTarget,
                value_type: ValueType::Target,
            }],
            operations: vec![
                Operation::ValidateTarget {
                    target,
                    target_spec: 1,
                },
                Operation::Capture {
                    capture_tag:
                        vizier_content_magic::CHOSEN_SOURCE_DAMAGE_REDIRECTION_TARGET_CAPTURE,
                    value: target,
                },
                Operation::ApplyAction {
                    kind: ActionKind::CreateChosenSourceDamageRedirection,
                    inputs: vec![target],
                    continuation_slot: Some(0),
                    item_bound: 1,
                },
                Operation::Return,
            ],
            required_capabilities: BTreeSet::from([
                Capability::TargetValidation,
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::CoreAction(ActionKind::CreateChosenSourceDamageRedirection),
            ]),
        });
    }
    if let EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
        amount: DamagePreventionAmount::AllBut(NumberExpr::Constant(unprevented)),
        subject: DamagePreventionSubject::Recipient(EffectRecipient::AbilityController),
        source: DamageSourceSpec::ChosenUnblockedCreature,
        kind: PreventedDamageKind::Combat,
        rider: DamagePreventionRider::None,
    }) = effect
    {
        let amount = Register::new(0, ValueType::Int);
        return Some(Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: Vec::new(),
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::CoreAction(ActionKind::CreateUnblockedCombatDamagePrevention),
            ]),
            operations: vec![
                Operation::ConstInt {
                    out: amount,
                    value: *unprevented,
                },
                Operation::ApplyAction {
                    kind: ActionKind::CreateUnblockedCombatDamagePrevention,
                    inputs: vec![amount],
                    continuation_slot: Some(0),
                    item_bound: 1,
                },
                Operation::Return,
            ],
        });
    }
    if matches!(
        effect,
        EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
            amount: DamagePreventionAmount::All,
            subject: DamagePreventionSubject::All,
            source: DamageSourceSpec::Any,
            kind: PreventedDamageKind::Combat,
            rider: DamagePreventionRider::None,
        })
    ) {
        return Some(Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: Vec::new(),
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([Capability::CoreAction(
                ActionKind::CreateCombatDamagePrevention,
            )]),
            operations: vec![
                Operation::ApplyAction {
                    kind: ActionKind::CreateCombatDamagePrevention,
                    inputs: Vec::new(),
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ],
        });
    }
    attached_redirection::lower_effect(effect)
        .or_else(|| chosen_source_target::lower_effect(effect))
        .or_else(|| lower_other_prevention_effect(effect))
}

fn lower_fixed_damage_redirection(effect: &EffectSpec) -> Option<Program> {
    if let EffectSpec::Primitive(crate::EffectPrimitive::ReplaceDamage {
        amount: DamageReplacementAmount::Next(NumberExpr::Constant(amount)),
        recipient: crate::EffectRecipient::Source,
        source: DamageSourceSpec::Any,
        outcome: DamageReplacementOutcome::RedirectTo(crate::EffectPlayer::SourceOwner),
    }) = effect
    {
        if *amount <= 0 {
            return None;
        }
        let target = Register::new(0, ValueType::Target);
        let owner = Register::new(1, ValueType::Player);
        let amount_register = Register::new(2, ValueType::Int);
        return Some(Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![target],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::OwnerQuery,
                Capability::CoreAction(ActionKind::CreateDamageRedirectionToPlayer),
            ]),
            operations: vec![
                Operation::Query {
                    out: owner,
                    kind: QueryKind::Owner,
                    inputs: vec![target],
                },
                Operation::ConstInt {
                    out: amount_register,
                    value: *amount,
                },
                Operation::ApplyAction {
                    kind: ActionKind::CreateDamageRedirectionToPlayer,
                    inputs: vec![target, owner, amount_register],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ],
        });
    }
    None
}

fn lower_other_prevention_effect(effect: &EffectSpec) -> Option<Program> {
    if let Some(program) = attached_object::lower(effect) {
        return Some(program);
    }
    if let Some(program) = lower_chosen_source_reflection(effect) {
        return Some(program);
    }
    if let Some(program) = lower_source_prevention(effect) {
        return Some(program);
    }
    if let Some(program) = lower_flying_creature_prevention(effect) {
        return Some(program);
    }
    if let EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
        amount: DamagePreventionAmount::All,
        subject: DamagePreventionSubject::Recipient(EffectRecipient::AbilityController),
        source: DamageSourceSpec::Chosen { color },
        kind: PreventedDamageKind::Any,
        rider,
    }) = effect
        && matches!(
            rider,
            DamagePreventionRider::None | DamagePreventionRider::GainLifeEqualToPrevented
        )
    {
        return Some(chosen_source_prevention_program(
            if color.is_some() {
                ChosenSourceFilterKind::Color
            } else {
                ChosenSourceFilterKind::Any
            },
            color.map_or(0, |color| i64::from(color.runtime_bit())),
            matches!(rider, DamagePreventionRider::GainLifeEqualToPrevented),
        ));
    }
    if let EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
        amount: DamagePreventionAmount::All,
        subject: DamagePreventionSubject::Recipient(EffectRecipient::AbilityController),
        source: DamageSourceSpec::ChosenColors(mask),
        kind: PreventedDamageKind::Any,
        rider: DamagePreventionRider::None,
    }) = effect
    {
        return Some(chosen_source_prevention_program(
            ChosenSourceFilterKind::Color,
            i64::from(*mask),
            false,
        ));
    }
    if let Some(program) = lower_chosen_source_half_prevention(effect) {
        return Some(program);
    }
    if let EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
        amount: DamagePreventionAmount::All,
        subject: DamagePreventionSubject::Recipient(EffectRecipient::AbilityController),
        source: DamageSourceSpec::ChosenPermanentType(permanent_type),
        kind: PreventedDamageKind::Any,
        rider: DamagePreventionRider::None,
    }) = effect
    {
        return Some(chosen_source_prevention_program(
            ChosenSourceFilterKind::PermanentType,
            i64::from(permanent_type.runtime_bit()),
            false,
        ));
    }
    lower_next_damage_prevention(effect)
}

fn lower_next_damage_prevention(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
        amount: DamagePreventionAmount::Next(amount),
        subject: DamagePreventionSubject::Recipient(recipient),
        source: DamageSourceSpec::Any,
        kind: PreventedDamageKind::Any,
        rider,
    }) = effect
    else {
        return None;
    };
    let repeatable_payment = match rider {
        DamagePreventionRider::None => None,
        DamagePreventionRider::RepeatablePayment(payment) => Some(payment),
        DamagePreventionRider::GainLifeEqualToPrevented
        | DamagePreventionRider::PutCountersEqualToPrevented { .. } => return None,
    };
    let (recipient, target, validate_target, mut next_register) = match recipient {
        crate::EffectRecipient::Target => (
            Register::new(0, ValueType::Target),
            Register::new(0, ValueType::Target),
            true,
            1,
        ),
        crate::EffectRecipient::AbilityController if repeatable_payment.is_none() => (
            Register::new(0, ValueType::Player),
            Register::new(1, ValueType::Target),
            false,
            2,
        ),
        crate::EffectRecipient::Source | crate::EffectRecipient::AttachedObject => (
            Register::new(0, ValueType::Target),
            Register::new(0, ValueType::Target),
            false,
            1,
        ),
        crate::EffectRecipient::TriggerEventObject
        | crate::EffectRecipient::OtherCreatures
        | crate::EffectRecipient::AdditionalCostObject
        | crate::EffectRecipient::AbilityController
        | crate::EffectRecipient::GrantingSourceController
        | crate::EffectRecipient::AllPlayers
        | crate::EffectRecipient::OpponentsOfAbilityController
        | crate::EffectRecipient::NotAbilityController
        | crate::EffectRecipient::SubjectController
        | crate::EffectRecipient::TriggerEventPlayer
        | crate::EffectRecipient::ActivePlayer
        | crate::EffectRecipient::ChosenPlayer { .. }
        | crate::EffectRecipient::ResolutionObject { .. }
        | crate::EffectRecipient::TargetCannotBePreventedOrRedirectedIfCreature
        | crate::EffectRecipient::AnnouncedTargets
        | crate::EffectRecipient::TargetController => return None,
    };
    let mut parameters = vec![recipient];
    let mut operations = Vec::new();
    if recipient.value_type != ValueType::Target {
        operations.push(Operation::AsTarget {
            out: target,
            input: recipient,
        });
    }
    if validate_target {
        operations.push(Operation::ValidateTarget {
            target,
            target_spec: 1,
        });
    }
    let shield = match amount {
        NumberExpr::Constant(value) => {
            let register = Register::new(next_register, ValueType::Int);
            next_register = next_register.checked_add(1)?;
            operations.push(Operation::ConstInt {
                out: register,
                value: *value,
            });
            register
        }
        NumberExpr::Variable(NumberVariable::ChosenX) => {
            let chosen_x = Register::new(next_register, ValueType::Int);
            next_register = next_register.checked_add(1)?;
            parameters.push(chosen_x);
            chosen_x
        }
        NumberExpr::Variable(
            NumberVariable::Star
            | NumberVariable::TargetManaValue
            | NumberVariable::ControllerSpeed,
        )
        | NumberExpr::Add(_, _)
        | NumberExpr::Extension(
            crate::NumberQuery::ControlledCreaturesWithCounterCount(_)
            | crate::NumberQuery::ControllerNonhandSpellsCastThisTurn
            | crate::NumberQuery::ControlledPermanentColorCount
            | crate::NumberQuery::SelectedManaSymbols { .. }
            | crate::NumberQuery::ControlledBasicLandTypeCount
            | crate::NumberQuery::GraveyardCardTypeCount(_)
            | crate::NumberQuery::TimesKicked(_)
            | crate::NumberQuery::ControllerOpponentsAttackedThisCombat
            | crate::NumberQuery::ControllerAttackingCreatureCount
            | crate::NumberQuery::ControlledColoredCreaturesCount(_)
            | crate::NumberQuery::ControlledCreatureCount
            | crate::NumberQuery::AdditionalCostObjectPower
            | crate::NumberQuery::GrantingObjectCounterCount(_)
            | crate::NumberQuery::SourceCounterCount(_),
        )
        | NumberExpr::Subtract(_, _) => return None,
    };
    let mut capabilities =
        BTreeSet::from([Capability::CoreAction(ActionKind::CreatePreventionShield)]);
    if validate_target {
        capabilities.insert(Capability::TargetValidation);
    }
    let mut inputs = vec![target, shield];
    if let Some(payment) = repeatable_payment {
        let [ManaSymbol::Generic(cost)] = payment.mana_cost.symbols.as_slice() else {
            return None;
        };
        let cost_register = Register::new(next_register, ValueType::Int);
        let amount_register = Register::new(next_register.checked_add(1)?, ValueType::Int);
        operations.extend([
            Operation::ConstInt {
                out: cost_register,
                value: i64::from(*cost),
            },
            Operation::ConstInt {
                out: amount_register,
                value: payment.amount,
            },
        ]);
        inputs.extend([cost_register, amount_register]);
    }
    operations.extend([
        Operation::ApplyAction {
            kind: ActionKind::CreatePreventionShield,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures: Vec::new(),
        required_capabilities: capabilities,
        operations,
    })
}

fn lower_chosen_source_reflection(effect: &EffectSpec) -> Option<Program> {
    matches!(
        effect,
        EffectSpec::Primitive(crate::EffectPrimitive::ReplaceDamage {
            amount: DamageReplacementAmount::All,
            recipient: EffectRecipient::AbilityController,
            source: DamageSourceSpec::Chosen { color: None },
            outcome: DamageReplacementOutcome::ReflectToSourceController,
        })
    )
    .then(|| Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::CreateChosenSourceDamageReflection),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::CreateChosenSourceDamageReflection,
                inputs: Vec::new(),
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

fn lower_source_prevention(effect: &EffectSpec) -> Option<Program> {
    matches!(
        effect,
        EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
            amount: DamagePreventionAmount::All,
            subject: DamagePreventionSubject::Recipient(EffectRecipient::AbilityController),
            source: DamageSourceSpec::Source,
            kind: PreventedDamageKind::Any,
            rider: DamagePreventionRider::None,
        })
    )
    .then(|| chosen_source_prevention_program(ChosenSourceFilterKind::Source, 0, false))
}
fn chosen_source_prevention_program(
    filter_kind_value: ChosenSourceFilterKind,
    filter_mask_value: i64,
    gain_life: bool,
) -> Program {
    let filter_kind = Register::new(0, ValueType::Int);
    let filter_mask = Register::new(1, ValueType::Int);
    let gain = Register::new(2, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::CreateChosenSourceDamagePrevention),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: filter_kind,
                value: filter_kind_value.runtime_tag(),
            },
            Operation::ConstInt {
                out: filter_mask,
                value: filter_mask_value,
            },
            Operation::ConstBool {
                out: gain,
                value: gain_life,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateChosenSourceDamagePrevention,
                inputs: vec![filter_kind, filter_mask, gain],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

fn chosen_source_half_prevention_program() -> Program {
    special_prevention_program(vizier_rules::SPECIAL_PREVENTION_CHOSEN_SOURCE_HALF)
}

fn special_prevention_program(mode_value: i64) -> Program {
    let mode = Register::new(0, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::SpecialDamagePrevention),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: mode,
                value: mode_value,
            },
            Operation::ApplyAction {
                kind: ActionKind::SpecialDamagePrevention,
                inputs: vec![mode],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

fn lower_chosen_source_half_prevention(effect: &EffectSpec) -> Option<Program> {
    matches!(
        effect,
        EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
            amount: DamagePreventionAmount::HalfRoundedDown,
            subject: DamagePreventionSubject::Recipient(EffectRecipient::AbilityController),
            source: DamageSourceSpec::Chosen { color: None },
            kind: PreventedDamageKind::Any,
            rider: DamagePreventionRider::None,
        })
    )
    .then(chosen_source_half_prevention_program)
}

#[cfg(test)]
#[path = "compiler_prevention_tests.rs"]
mod tests;

fn lower_flying_creature_prevention(effect: &EffectSpec) -> Option<Program> {
    if !matches!(
        effect,
        EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
            amount: DamagePreventionAmount::All,
            subject: DamagePreventionSubject::Recipient(EffectRecipient::AbilityController),
            source: DamageSourceSpec::FlyingCreatures,
            kind: PreventedDamageKind::Any,
            rider: DamagePreventionRider::None,
        })
    ) {
        return None;
    }
    Some(special_prevention_program(
        vizier_rules::SPECIAL_PREVENTION_FLYING_CREATURES,
    ))
}
