//! Optional entry returns share the canonical target-movement continuation.
use crate::{AbilityAst, AbilityZone, EffectSpec, TargetSpecPredicate, ZoneMoveDestination};

pub(crate) fn bounded_optional_return(
    card_type: crate::PermanentType,
    maximum_mana_value: u32,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let mut movement = crate::TargetMoveSpec::from(ZoneMoveDestination::OwnerHand);
    movement.optional = true;
    let mut ast = super::source_entry_trigger_ast(
        None,
        None,
        vec![EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(
            movement,
        ))],
    );
    let AbilityAst::TriggeredEffects { targets, .. } = &mut ast else {
        return None;
    };
    targets.push(crate::ability_spec::one(
        TargetSpecPredicate::SourceControllerZoneCardsWithTypesAndManaValue {
            zone: AbilityZone::Graveyard,
            card_types: vec![card_type],
            maximum_mana_value,
        },
    ));
    Some((
        ast,
        "trigger.source_enters_optional_bounded_return",
        "zone.source_entry_optional_bounded_return",
    ))
}

pub(crate) fn graveyard_discard_draw(
    count: i64,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    if count < 1 {
        return None;
    }
    let mut ast = super::source_entry_trigger_ast(
        None,
        None,
        vec![EffectSpec::Primitive(
            crate::EffectPrimitive::DiscardOneThenDraw {
                discard: vizier_content_text::effect::DiscardSelection::EntireHand,
                count: crate::NumberExpr::Constant(count),
                recipient: crate::EffectRecipient::AbilityController,
                optional: true,
            },
        )],
    );
    if let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast {
        trigger.from_zone = Some(AbilityZone::Graveyard);
        trigger.observation_condition =
            Some(crate::TriggerObservationCondition::FromSourceControllersZone);
    }
    Some((
        ast,
        "trigger.source_graveyard_discard_draw",
        "card_flow.source_graveyard_discard_draw",
    ))
}

pub(super) fn lower_discard_draw(effect: &EffectSpec) -> Option<vizier_rules::Program> {
    use vizier_rules::{
        ActionKind, Capability, CaptureKind, CaptureSpec, DecisionKind, Operation, Program,
        ProgramKind, Register, SelectorKind, ValueType,
    };
    let EffectSpec::Primitive(crate::EffectPrimitive::DiscardOneThenDraw {
        discard: vizier_content_text::effect::DiscardSelection::EntireHand,
        count: crate::NumberExpr::Constant(count),
        recipient: crate::EffectRecipient::AbilityController,
        optional,
    }) = effect
    else {
        return None;
    };
    if !(1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(count) {
        return None;
    }
    let player = Register::new(0, ValueType::Player);
    let options = Register::new(1, ValueType::DecisionOptionSet);
    let answer = Register::new(2, ValueType::Bool);
    let number = Register::new(3, ValueType::Int);
    let body = vec![
        Operation::ApplyAction {
            kind: ActionKind::DiscardHand,
            inputs: vec![player],
            continuation_slot: None,
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ConstInt {
            out: number,
            value: *count,
        },
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::Draw,
            inputs: vec![player, number],
        },
    ];
    let mut operations = vec![Operation::Capture {
        capture_tag: 0,
        value: player,
    }];
    let mut required_capabilities = std::collections::BTreeSet::from([
        Capability::CoreAction(ActionKind::DiscardHand),
        Capability::DrawProposal,
    ]);
    if *optional {
        required_capabilities.extend([Capability::CandidateSelection, Capability::PlayerDecision]);
        operations.extend([
            Operation::Select {
                out: options,
                selector: SelectorKind::BooleanOptions,
                inputs: Vec::new(),
                maximum: 2,
            },
            Operation::Choose {
                out: answer,
                player,
                options,
                kind: DecisionKind::Boolean,
                continuation_slot: 0,
                maximum: 1,
            },
            Operation::If {
                condition: answer,
                then_operations: body,
                else_operations: Vec::new(),
            },
        ]);
    } else {
        operations.extend(body);
    }
    operations.push(Operation::Return);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player],
        captures: vec![CaptureSpec {
            tag: 0,
            kind: CaptureKind::ControllerAtCreation,
            value_type: ValueType::Player,
        }],
        required_capabilities,
        operations,
    })
}

pub(crate) mod spell_return {
    //! Cast-triggered optional reanimation with a subtype union in the controller's graveyard.
    use crate::{
        AbilityAst, AbilityZone, EffectSpec, TargetSpecPredicate, TriggerControllerScope,
        TriggerEventKind, TriggerSubject, ZoneMoveDestination,
    };
    pub(crate) fn optional_return(
        subtypes: Vec<String>,
    ) -> Option<(AbilityAst, &'static str, &'static str)> {
        let mut movement =
            crate::TargetMoveSpec::from(ZoneMoveDestination::SourceControllerBattlefield);
        movement.optional = true;
        let mut ast = crate::compiler_triggers::source_entry_trigger_ast(
            None,
            None,
            vec![EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(
                movement,
            ))],
        );
        let AbilityAst::TriggeredEffects {
            trigger,
            active_zones,
            targets,
            ..
        } = &mut ast
        else {
            return None;
        };
        trigger.event = TriggerEventKind::SpellCast;
        trigger.from_zone = None;
        trigger.to_zone = None;
        trigger.subject = TriggerSubject::Source;
        trigger.controller_scope = TriggerControllerScope::SourceController;
        *active_zones = vec![AbilityZone::Stack];
        targets.push(crate::ability_spec::one(
            TargetSpecPredicate::SourceControllerZoneCreatureCardsWithAnySubtype {
                zone: AbilityZone::Graveyard,
                subtypes,
            },
        ));
        Some((
            ast,
            "trigger.source_spell_cast_optional_return",
            "zone.source_spell_cast_optional_return",
        ))
    }
}

pub(crate) fn entry_attack_modes(
    spell: crate::SpellEffectSpec,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let mut ast = super::source_entry_trigger_ast(None, None, Vec::new());
    let AbilityAst::TriggeredEffects {
        trigger,
        mode_choice,
        ..
    } = &mut ast
    else {
        return None;
    };
    trigger.additional_events = vec![crate::TriggerEventKind::AttackersDeclared];
    *mode_choice = spell.mode_choice;
    Some((
        ast,
        "trigger.source_entry_or_attack_modal",
        "modal.source_entry_or_attack",
    ))
}

pub(crate) mod pump_set {
    //! Entry effects apply the existing locked creature-set pump and keyword action.
    use crate::{
        AbilityAst, AbilityKind, AbilitySpec, EffectDuration, EffectRecipient, EffectSpec,
        NumberExpr, ObjectSetSelector, PermanentType,
    };

    pub(crate) fn entry(
        power: i64,
        toughness: i64,
        keyword: Option<crate::GrantedKeyword>,
        controller: EffectRecipient,
        exclude_source: bool,
    ) -> Option<(AbilityAst, &'static str, &'static str)> {
        let mechanic = if keyword.is_some() {
            "modify.creature_set_power_toughness_entry_keyword_eot"
        } else {
            "modify.creature_set_power_toughness_entry_eot"
        };
        let mut ast = crate::compiler_triggers::source_entry_trigger_ast(
            None,
            None,
            vec![EffectSpec::Primitive(
                crate::EffectPrimitive::ModifyCharacteristicsOfSet {
                    changes: crate::CharacteristicValues {
                        values: [NumberExpr::Constant(power), NumberExpr::Constant(toughness)],
                        keys: std::marker::PhantomData,
                    },
                    selection: crate::MagicCharacteristicSetSelection {
                        color: None,
                        attacking: false,
                        blocking: false,
                        exclude_source,
                        selector: Some(ObjectSetSelector {
                            color: None,
                            color_negated: false,
                            region: vizier_rules::RegionKind::Battlefield,
                            region_owner: None,
                            permanent_types: vec![PermanentType::Creature],
                            controller: Some(controller),
                            owner: None,
                            required_subtypes: Vec::new(),
                            excluded_subtypes: Vec::new(),
                            excluded_keywords: Vec::new(),
                            nontoken: false,
                            tapped: None,
                            tap_history: crate::ObjectSetTapHistory::Any,
                            original_expansion: None,
                            exclude_source: false,
                        }),
                        relation: crate::MagicCharacteristicSetRelation::Any,
                    },
                    scale_by_count: false,
                    rider: keyword,
                },
            )],
        );
        let AbilityAst::TriggeredEffects { duration, .. } = &mut ast else {
            return None;
        };
        *duration = Some(EffectDuration::UntilEndOfTurn);
        Some((ast, "trigger.source_enters_pump_set", mechanic))
    }

    pub(crate) fn lower(spec: &AbilitySpec) -> Option<vizier_rules::Program> {
        if spec.kind != AbilityKind::Triggered || !spec.targets.is_empty() {
            return None;
        }
        let [
            effect @ EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet {
                ..
            }),
        ] = spec.effects.as_slice()
        else {
            return None;
        };
        Some(
            crate::compiler_continuous_effect::object_set_pump_resolution(
                effect,
                spec.duration.clone()?,
                vizier_rules::ProgramKind::TriggerResolution,
            ),
        )
    }
}

pub(crate) mod attack_tokens {
    use crate::{AbilityAst, EffectSpec, TriggerControllerScope, TriggerEventKind, TriggerSubject};

    pub(crate) fn create(
        count: i64,
        mut token: crate::TokenSpec,
    ) -> Option<(AbilityAst, &'static str, &'static str)> {
        token.entry_mode = crate::TokenEntryMode::TappedAttacking;
        let mut ast = crate::compiler_triggers::source_entry_trigger_ast(
            None,
            None,
            vec![EffectSpec::CreateToken {
                count: crate::ResolutionNumberExpression::Constant(count),
                token,
            }],
        );
        let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
            return None;
        };
        trigger.event = TriggerEventKind::AttackersDeclared;
        trigger.subject = TriggerSubject::Source;
        trigger.controller_scope = TriggerControllerScope::SourceController;
        trigger.from_zone = None;
        trigger.to_zone = None;
        Some((
            ast,
            "trigger.source_attacks_create_attacking_tokens",
            "object.source_attacks_create_attacking_tokens",
        ))
    }
}

pub(crate) mod attack_payment {
    //! Source attack with a fixed payment alternative to controller damage.
    use crate::compiler_triggers::{
        AbilityAst, EffectSpec, ResolutionPaymentCostSpec, ResolutionPaymentSpec,
        SourceTapCondition, TriggerControllerScope, TriggerEffect, TriggerPlayer, TriggerSpec,
        TriggerSubject,
    };
    pub(crate) fn attack_pay_or_damage(cost: crate::ManaCostExpr, amount: i64) -> AbilityAst {
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: crate::TriggerEventKind::AttackersDeclared,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::Source,
                resolution_payment: Some(ResolutionPaymentSpec {
                    cost: ResolutionPaymentCostSpec::Fixed(cost),
                    payer: TriggerPlayer::AbilityController,
                    effect_on: crate::ResolutionPaymentOutcome::Declined,
                    repetition: crate::ResolutionPaymentRepetition::Once,
                    preparation_effects: Vec::new(),
                    alternate_effects: Vec::new(),
                }),
                resolution_sacrifice: None,
            },
            vec![EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamage {
                    player: TriggerPlayer::AbilityController,
                    amount,
                },
            }],
        )
    }
}
