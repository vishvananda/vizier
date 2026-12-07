fn upkeep_sacrifice_conditional_subtype(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let ("upkeep_sacrifice_permanent_conditional_subtype_damage", [card_type, subtype, amount]) = (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) else {
        return Ok(None);
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::StepOrPhase,
                step: Some(TriggerStep::Upkeep),
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: vizier_content_magic::TriggerActivationCostFilter::Any,
                activation_kind_filter: vizier_content_magic::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: vizier_content_magic::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::SourceController,
                exclude_source: false,
                subject: TriggerSubject::Any,
                resolution_payment: None,
                resolution_sacrifice: Some(vizier_content_magic::ResolutionSacrificeSpec {
                    unless_opponent_counters: None,
                    predicate: TargetSpecPredicate::PermanentTypes(vec![permanent_type_operand(
                        card_type,
                    )?]),
                    controller: TriggerPlayer::AbilityController,
                    chooser: vizier_content_magic::ResolutionSacrificeChooser::Controller,
                    exclude_source: false,
                    source_only: false,
                    minimum: 1,
                    effect_on: vizier_content_magic::ResolutionSacrificeOutcome::Sacrificed,
                }),
            },
            EffectSpec::Conditional {
                condition: vizier_content_magic::EffectCondition::ResolutionObjectHasSubtype(
                    target_subtype_operand(subtype)?,
                ),
                effect: Box::new(EffectSpec::TriggerPlayerChange {
                    effect: TriggerEffect::DealDamage {
                        player: TriggerPlayer::AbilityController,
                        amount: positive_i64_operand(
                            amount,
                            "conditional sacrifice damage amount",
                        )?,
                    },
                }),
                otherwise: None,
            },
        ),
    }))
}
