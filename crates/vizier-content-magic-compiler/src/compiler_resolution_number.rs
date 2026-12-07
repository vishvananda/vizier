use crate::{
    AbilitySpec, EffectSpec, ManaValueOutput, ResolutionNumberChoiceDefinition,
    ResolutionNumberExpression,
};

/// Lower source semantics to a choice declaration once, alongside its program.
pub(crate) fn choice(spec: &AbilitySpec) -> Option<ResolutionNumberChoiceDefinition> {
    if let Some(crate::ResolutionPaymentSpec {
        cost:
            crate::ResolutionPaymentCostSpec::SourceCounters {
                counter,
                amount: ResolutionNumberExpression::ResolutionVariable { variable },
            },
        ..
    }) = &spec.resolution_payment
    {
        return Some(ResolutionNumberChoiceDefinition {
            variable: *variable,
            minimum: ResolutionNumberExpression::Constant(0),
            maximum: ResolutionNumberExpression::SourceCounterCount { counter: *counter },
        });
    }
    match spec.effects.as_slice() {
        [EffectSpec::PutSourceCountersUpToActivationX { .. }] => {
            Some(ResolutionNumberChoiceDefinition {
                variable: 1,
                minimum: ResolutionNumberExpression::Constant(0),
                maximum: ResolutionNumberExpression::ActivationVariable { variable: 0 },
            })
        }
        [
            EffectSpec::AddControllerManaFromObjectManaValue {
                output: ManaValueOutput::Combination(_),
                object_index,
                additional: 0,
                spend_restrictions,
            },
        ] if spend_restrictions.is_empty() => Some(ResolutionNumberChoiceDefinition {
            variable: 1,
            minimum: ResolutionNumberExpression::Constant(0),
            maximum: ResolutionNumberExpression::ObjectManaValue {
                object_index: *object_index,
            },
        }),
        _ => None,
    }
}

pub(super) fn validate_quantities(ast: &crate::AbilityAst) -> Result<(), &'static str> {
    let spec = crate::AbilitySpec::from_ast(ast);
    let additional_cost_objects = spec
        .additional_costs
        .iter()
        .filter(|cost| {
            matches!(
                cost,
                crate::AdditionalCostSpec::Sacrifice(_) | crate::AdditionalCostSpec::Exile(_)
            )
        })
        .count();
    let variable = choice(&spec).map(|choice| choice.variable).or_else(|| {
        match spec.resolution_payment.as_ref()?.cost {
            crate::ResolutionPaymentCostSpec::MoveSelectedPermanents {
                quantity_variable, ..
            } => Some(quantity_variable),
            _ => None,
        }
    });
    let allows_source_counter_clear = spec
        .trigger
        .as_ref()
        .is_some_and(|trigger| matches!(trigger.event, crate::TriggerEventKind::StateTrigger));
    for effect in &spec.effects {
        validate_quantity(
            effect,
            variable,
            additional_cost_objects,
            0,
            allows_source_counter_clear,
        )?;
    }
    if let Some(payment) = &spec.resolution_payment {
        for effect in payment
            .preparation_effects
            .iter()
            .chain(&payment.alternate_effects)
        {
            validate_quantity(effect, None, additional_cost_objects, 0, false)?;
        }
    }
    Ok(())
}

fn validate_quantity(
    effect: &EffectSpec,
    variable: Option<u16>,
    additional_cost_objects: usize,
    depth: u8,
    allows_source_counter_clear: bool,
) -> Result<(), &'static str> {
    if depth >= 16 {
        return Err("nested resolution quantity exceeds the compilation bound");
    }
    match effect {
        EffectSpec::AddControllerManaFromObjectManaValue {
            output: ManaValueOutput::ChosenColor,
            object_index,
            ..
        } if usize::from(*object_index) >= additional_cost_objects => {
            Err("chosen-color mana has no matching additional-cost object")
        }
        EffectSpec::CreateToken { count, .. } => match count {
            ResolutionNumberExpression::OpponentsDamageThisTurn => Ok(()),
            ResolutionNumberExpression::Constant(value)
                if (1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(value) =>
            {
                Ok(())
            }
            ResolutionNumberExpression::ResolutionVariable { variable: slot }
                if variable == Some(*slot) =>
            {
                Ok(())
            }
            ResolutionNumberExpression::EmergeSacrificeToughness {
                object_index: 0,
                otherwise,
            } if (1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(otherwise) => Ok(()),
            ResolutionNumberExpression::ObjectManaValue { object_index }
                if *object_index < vizier_rules::MAXIMUM_BOUNDED_ITEMS =>
            {
                Ok(())
            }
            _ => Err("unsupported or unbound token quantity"),
        },
        EffectSpec::ChangeSourceCounters { amount, .. } => match amount {
            ResolutionNumberExpression::Constant(_) => Ok(()),
            ResolutionNumberExpression::SourcePower
            | ResolutionNumberExpression::SourceCounterCount { .. }
                if allows_source_counter_clear =>
            {
                Ok(())
            }
            ResolutionNumberExpression::ObjectManaValue { object_index }
                if usize::from(*object_index) < additional_cost_objects =>
            {
                Ok(())
            }
            ResolutionNumberExpression::ResolutionVariable { variable: slot }
                if variable == Some(*slot) =>
            {
                Ok(())
            }
            _ => Err("unsupported or unbound source-counter quantity"),
        },
        crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
            dynamic_count:
                Some(
                    ResolutionNumberExpression::SourcePower
                    | ResolutionNumberExpression::SourceCounterCount { .. }
                    | ResolutionNumberExpression::OpponentsDamageThisTurn
                    | ResolutionNumberExpression::SourceCharacteristicCount { .. }
                    | ResolutionNumberExpression::ActivationVariable { .. },
                ),
            ..
        }) => Ok(()),
        crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
            dynamic_count: Some(ResolutionNumberExpression::ResolutionVariable { variable: slot }),
            ..
        }) if variable == Some(*slot) => Ok(()),
        crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
            dynamic_count: Some(_),
            ..
        }) => Err("unsupported dynamic mana quantity"),
        EffectSpec::BinaryBranch {
            success, failure, ..
        } => {
            for effect in success.iter().chain(failure) {
                validate_quantity(
                    effect,
                    None,
                    additional_cost_objects,
                    depth + 1,
                    allows_source_counter_clear,
                )?;
            }
            Ok(())
        }
        EffectSpec::Conditional {
            effect, otherwise, ..
        } => {
            validate_quantity(
                effect,
                None,
                additional_cost_objects,
                depth + 1,
                allows_source_counter_clear,
            )?;
            if let Some(effect) = otherwise {
                validate_quantity(
                    effect,
                    None,
                    additional_cost_objects,
                    depth + 1,
                    allows_source_counter_clear,
                )?;
            }
            Ok(())
        }
        EffectSpec::ScheduleEffect {
            effect: crate::ScheduledPayload::Resolve(effect),
            ..
        }
        | EffectSpec::CreateDelayedZoneChangeTrigger { effect, .. } => validate_quantity(
            effect,
            None,
            additional_cost_objects,
            depth + 1,
            allows_source_counter_clear,
        ),
        EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
            followup: Some(crate::SourceMovementFollowup::Effects(effects)),
            ..
        })) => {
            for effect in effects {
                validate_quantity(
                    effect,
                    None,
                    additional_cost_objects,
                    depth + 1,
                    allows_source_counter_clear,
                )?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
#[path = "resolution_quantity_tests.rs"]
mod quantity_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ArtifactError, LoadedCardPack, ReminderPolicy, RulesTextRenderer};

    const SOURCE: &str = include_str!("../../../fixtures/cards/resolution-number-choice.jsonl");

    fn pack() -> LoadedCardPack {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let card = crate::compile_oracle_fixture(SOURCE, &ruleset).expect("source");
        let evidence = crate::draft_evidence(&[card]).expect("evidence");
        let bytes = crate::compile_oracle_fixture_artifact(SOURCE, &evidence).expect("artifact");
        crate::load_cardpack(&bytes).expect("pack")
    }

    #[test]
    fn resolution_number_choice_compiles_round_trips_and_renders_without_identity_dispatch() {
        let pack = pack();
        let ability = &pack.catalog.abilities[1];
        assert_eq!(
            ability.resolution_number_choice.as_deref(),
            Some(&ResolutionNumberChoiceDefinition {
                variable: 1,
                minimum: ResolutionNumberExpression::Constant(0),
                maximum: ResolutionNumberExpression::ActivationVariable { variable: 0 },
            })
        );
        let bytes = crate::encode_cardpack(&pack).expect("encode");
        assert_eq!(
            crate::encode_cardpack(&crate::load_cardpack(&bytes).expect("load"))
                .expect("re-encode"),
            bytes
        );
        let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert_eq!(
            report.plain_text(&pack.catalog).expect("text"),
            "This creature enters with three +1/+0 counters on it.\n{X}, {T}: Put up to X +1/+0 counters on this creature. This ability can't cause the total number of +1/+0 counters on this creature to be greater than seven. Activate only during your upkeep."
        );
        let mut changed = pack.catalog.clone();
        changed.abilities[1]
            .resolution_number_choice
            .as_mut()
            .expect("choice")
            .variable = 19;
        assert_ne!(changed.canonical_hash(), pack.catalog.canonical_hash());
        crate::validate::catalog_ability_shapes(&changed)
            .expect("independent resolution variable slot");
    }

    #[test]
    fn resolution_number_choice_rejects_invalid_staging_and_unrendered_semantics() {
        let pack = pack();
        {
            let mut changed = pack.catalog.clone();
            changed.abilities[1]
                .resolution_number_choice
                .as_mut()
                .expect("choice")
                .variable = 0;
            assert!(
                crate::validate::catalog_ability_shapes(&changed).is_err(),
                "activation slot collision"
            );
        }
        for maximum in [
            ResolutionNumberExpression::Constant(-1),
            ResolutionNumberExpression::ActivationVariable { variable: 1 },
            ResolutionNumberExpression::ObjectManaValue { object_index: 0 },
        ] {
            let mut changed = pack.catalog.clone();
            changed.abilities[1]
                .resolution_number_choice
                .as_mut()
                .expect("choice")
                .maximum = maximum;
            assert!(crate::validate::catalog_ability_shapes(&changed).is_err());
        }
        for choice in [
            None,
            Some(ResolutionNumberChoiceDefinition {
                variable: 1,
                minimum: ResolutionNumberExpression::Constant(0),
                maximum: ResolutionNumberExpression::Constant(7),
            }),
        ] {
            let mut changed = pack.clone();
            changed.catalog.abilities[1].resolution_number_choice = choice.map(Box::new);
            changed.manifest.catalog_hash = changed.catalog.canonical_hash();
            assert!(matches!(
                crate::encode_cardpack(&changed),
                Err(ArtifactError::RulesText(_))
            ));
        }
        let mut changed = pack.catalog.clone();
        changed.abilities[1].resolution_payment =
            Some(Box::new(crate::ResolutionPaymentDefinition {
                cost: crate::ResolutionPaymentCost::AnyAmount,
                payer: crate::TriggerPlayer::AbilityController,
                effect_on: crate::ResolutionPaymentOutcome::Paid,
                preparation_program: None,
                alternate_program: None,
            }));
        assert!(
            crate::validate::catalog_ability_shapes(&changed).is_err(),
            "unsupported second stage"
        );
    }
}
