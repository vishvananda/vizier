//! Constant static base values share layer 7b and timestamp order with resolved effects.
use super::super::static_matching::{LayersRead, MatchingScope};
use super::super::{CharacteristicQuery, matching_static_contributions_for_scope};
use super::{
    CharacteristicEffectApplication, CharacteristicError, ContinuousLayer, CurrentCharacteristics,
    PowerToughnessLayer, layer_order,
};
use crate::state::{CharacteristicEffectOperation, ObjectReference, Timestamp, TypedValue};
use vizier_content_magic::StaticOperation;
use vizier_core::CheckedI64;

pub(super) fn apply(
    application: &CharacteristicEffectApplication<'_>,
    query: &mut CharacteristicQuery<'_>,
    effects: &[layer_order::ApplicableEffectPart<'_>],
    current: &mut CurrentCharacteristics,
    include_retained: bool,
    base_values: &mut Option<super::super::power_toughness::Values>,
) -> Result<usize, CharacteristicError> {
    let set_layer = ContinuousLayer::PowerToughness(PowerToughnessLayer::Set);
    let counters = ContinuousLayer::PowerToughness(PowerToughnessLayer::Counters);
    let start =
        application.apply_before_layer_with_statics_deferred(effects, current, set_layer)?;
    let locked_bases = super::super::static_contribution::apply_earlier(
        query,
        application.object,
        current,
        effects,
        include_retained,
    )?;
    let game = application
        .state
        .objects()
        .get(application.object)
        .ok_or(CharacteristicError::UnknownObject)?
        .game;
    let contributions = if application.state.has_static_base_power_toughness_sources(
        game,
        application.catalog,
        application.rules,
    )? {
        matching_static_contributions_for_scope(
            query.state,
            query.catalog,
            query.rules,
            application.object,
            current,
            MatchingScope {
                sources: crate::state::StaticContributionSourceScope::BasePowerToughness,
                include_retained,
                granted: true,
                defer_keywords: false,
                layers: LayersRead::Any,
            },
        )?
    } else {
        Vec::new()
    };
    let bases = contributions
        .into_iter()
        .filter(|contribution| {
            matches!(
                contribution.operation,
                StaticOperation::SetConstantBasePowerToughness { .. }
                    | StaticOperation::SetConstantBasePower { .. }
                    | StaticOperation::SetConstantBaseToughness { .. }
                    | StaticOperation::SetBasePowerToughnessByValue { .. }
                    | StaticOperation::SetBasePowerByValue { .. }
                    | StaticOperation::SetBaseToughnessByValue { .. }
                    | StaticOperation::AnimateBasicLand { .. }
            )
        })
        .collect::<Vec<_>>();
    // The paired program selected its objects in layer 4. A fresh match in
    // 7b must neither add a new object nor duplicate a continued operation.
    let mut selected = Vec::with_capacity(bases.len());
    for base in bases {
        if matches!(
            base.operation,
            StaticOperation::SetConstantBasePowerToughness { .. }
        ) && super::super::static_contribution::paired_constant_base_program(
            query.catalog,
            &base,
        )? {
            continue;
        }
        selected.push(base);
    }
    let mut bases = selected;
    bases.extend(locked_bases);
    for base in &mut bases {
        if let Some(granted) = granted_at(application, effects, base)? {
            base.timestamp = base.timestamp.max(granted);
        }
    }
    bases.sort_by_key(super::super::MatchingStaticContribution::order_key);
    let mut bases = bases.into_iter().peekable();
    let mut record = super::super::perpetual_layers::Pending::base_power_toughness(
        application.state,
        application.object,
    );
    for (index, effect) in effects.iter().enumerate().skip(start) {
        while bases.peek().is_some_and(|base| {
            effect.layer > set_layer
                || effect.layer == set_layer && base.timestamp <= effect.timestamp
        }) {
            let base = bases.next().expect("peeked base contribution");
            record.apply_before(
                set_layer,
                Some(base.timestamp),
                application.catalog,
                current,
            );
            if base.condition_holds(query)? {
                set(application, &base, current)?;
            }
        }
        let time = (effect.layer == set_layer).then_some(effect.timestamp);
        record.apply_before(set_layer, time, application.catalog, current);
        // The base numbers stand before the first later change (rule 208.4b).
        if effect.layer > set_layer {
            base_values.get_or_insert((current.power, current.toughness));
        }
        if effect.layer >= counters {
            return Ok(index);
        }
        application.apply_one(effect, current, None)?;
    }
    for base in bases {
        record.apply_before(
            set_layer,
            Some(base.timestamp),
            application.catalog,
            current,
        );
        if base.condition_holds(query)? {
            set(application, &base, current)?;
        }
    }
    record.apply_before(set_layer, None, application.catalog, current);
    base_values.get_or_insert((current.power, current.toughness));
    Ok(effects.len())
}

/// Rule 613.7a: a static ability takes the later of its object's timestamp
/// and the time at which the object got the ability. One walk of the effects
/// on the source, for each contribution that sets a base value.
fn granted_at(
    application: &CharacteristicEffectApplication<'_>,
    effects: &[layer_order::ApplicableEffectPart<'_>],
    base: &super::super::MatchingStaticContribution<'_>,
) -> Result<Option<Timestamp>, CharacteristicError> {
    // An effect that outlasts its source (rule 611.3a) keeps the time that
    // it has. A source that left has no later effects to read.
    if application.state.objects().get(base.source).is_none() {
        return Ok(None);
    }
    let of_source;
    let effects = if base.source == application.object {
        effects
    } else {
        of_source = layer_order::ordered_applicable_effects(application.state, base.source)?;
        &of_source
    };
    let source = TypedValue::Object(ObjectReference::Live(base.source));
    let ability = TypedValue::AbilityDefinition(base.source_ability);
    Ok(effects
        .iter()
        .filter(|part| {
            matches!(
                application.rules.effect_operation(part.operation),
                Some(
                    CharacteristicEffectOperation::GrantAbility {
                        target_capture,
                        ability_capture,
                    } | CharacteristicEffectOperation::GrantAbilityWithSpending {
                        target_capture,
                        ability_capture,
                        ..
                    } | CharacteristicEffectOperation::GrantAbilityInstance {
                        target_capture,
                        ability_capture,
                    }
                ) if part.captures.get(target_capture) == Some(&source)
                    && part.captures.get(ability_capture) == Some(&ability)
            )
        })
        .map(|part| part.timestamp)
        .max())
}

fn set(
    application: &CharacteristicEffectApplication<'_>,
    contribution: &super::super::MatchingStaticContribution<'_>,
    current: &mut CurrentCharacteristics,
) -> Result<(), CharacteristicError> {
    let (power, toughness) = match &contribution.operation {
        StaticOperation::SetBasePowerToughnessByValue {
            power,
            toughness,
            fixed_power,
            fixed_toughness,
        } => super::super::static_contribution::value_of(
            application.state,
            application.rules,
            contribution,
            [(*power, *fixed_power), (*toughness, *fixed_toughness)],
        )?,
        StaticOperation::SetBasePowerByValue { factor, fixed } => {
            let (power, _) = super::super::static_contribution::value_of(
                application.state,
                application.rules,
                contribution,
                [(*factor, *fixed), (0, 0)],
            )?;
            current.power = Some(CheckedI64::new(power));
            return Ok(());
        }
        StaticOperation::SetBaseToughnessByValue { factor, fixed } => {
            let (_, toughness) = super::super::static_contribution::value_of(
                application.state,
                application.rules,
                contribution,
                [(0, 0), (*factor, *fixed)],
            )?;
            current.toughness = Some(CheckedI64::new(toughness));
            return Ok(());
        }
        // One side of the base value keeps what earlier layers gave.
        StaticOperation::SetConstantBasePower { power } => {
            current.power = Some(CheckedI64::new(*power));
            return Ok(());
        }
        StaticOperation::SetConstantBaseToughness { toughness } => {
            current.toughness = Some(CheckedI64::new(*toughness));
            return Ok(());
        }
        StaticOperation::SetConstantBasePowerToughness { power, toughness }
        | StaticOperation::AnimateBasicLand {
            power, toughness, ..
        } => (*power, *toughness),
        StaticOperation::AnimateNoncreatureArtifactManaValue { .. }
        | StaticOperation::SetBasePowerToughnessToManaValue => {
            let mana_value = super::super::static_contribution::permanent_mana_value(
                application.state,
                application.catalog,
                application.object,
            )?
            .get();
            (mana_value, mana_value)
        }
        StaticOperation::SetBasePowerToughnessToCounterCount { counter } => {
            let object = application
                .state
                .objects()
                .get(application.object)
                .ok_or(CharacteristicError::UnknownObject)?;
            let count = object
                .counters
                .get(&crate::counter_kind::kind_id(*counter))
                .map_or(0, |amount| amount.get());
            (count, count)
        }
        _ => unreachable!("filtered base contribution"),
    };
    current.power = Some(CheckedI64::new(power));
    current.toughness = Some(CheckedI64::new(toughness));
    Ok(())
}
