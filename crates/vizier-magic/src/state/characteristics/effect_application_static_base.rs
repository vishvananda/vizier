//! Constant static base values share layer 7b and timestamp order with resolved effects.
use super::super::{CharacteristicQuery, matching_static_contributions_for_scope};
use super::{
    CharacteristicEffectApplication, CharacteristicError, ContinuousLayer, CurrentCharacteristics,
    PowerToughnessLayer, layer_order,
};
use vizier_content_magic::StaticOperation;
use vizier_core::CheckedI64;

pub(super) fn apply(
    application: &CharacteristicEffectApplication<'_>,
    query: &mut CharacteristicQuery<'_>,
    effects: &[layer_order::ApplicableEffectPart<'_>],
    current: &mut CurrentCharacteristics,
    include_retained: bool,
) -> Result<usize, CharacteristicError> {
    let set_layer = ContinuousLayer::PowerToughness(PowerToughnessLayer::Set);
    let counters = ContinuousLayer::PowerToughness(PowerToughnessLayer::Counters);
    let start =
        application.apply_before_layer_with_statics_deferred(effects, current, set_layer)?;
    let artifact_bases = super::super::static_contribution::apply_earlier(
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
            crate::state::StaticContributionSourceScope::BasePowerToughness,
            include_retained,
        )?
    } else {
        Vec::new()
    };
    let mut bases = contributions
        .into_iter()
        .filter(|contribution| {
            matches!(
                contribution.operation,
                StaticOperation::SetConstantBasePowerToughness { .. }
                    | StaticOperation::AnimateBasicLand { .. }
            )
        })
        .collect::<Vec<_>>();
    bases.extend(artifact_bases);
    bases.sort_by_key(super::super::MatchingStaticContribution::order_key);
    let mut bases = bases.into_iter().peekable();
    for (index, effect) in effects.iter().enumerate().skip(start) {
        while bases.peek().is_some_and(|base| {
            effect.layer > set_layer
                || effect.layer == set_layer && base.timestamp <= effect.timestamp
        }) {
            let base = bases.next().expect("peeked base contribution");
            if base.condition_holds(query)? {
                set(application, &base.operation, current)?;
            }
        }
        if effect.layer >= counters {
            return Ok(index);
        }
        application.apply_one(effect, current, None)?;
    }
    for base in bases {
        if base.condition_holds(query)? {
            set(application, &base.operation, current)?;
        }
    }
    Ok(effects.len())
}

fn set(
    application: &CharacteristicEffectApplication<'_>,
    operation: &StaticOperation,
    current: &mut CurrentCharacteristics,
) -> Result<(), CharacteristicError> {
    let (power, toughness) = match operation {
        StaticOperation::SetConstantBasePowerToughness { power, toughness }
        | StaticOperation::AnimateBasicLand {
            power, toughness, ..
        } => (*power, *toughness),
        StaticOperation::AnimateNoncreatureArtifactManaValue { .. } => {
            let mana_value = super::super::static_contribution::permanent_mana_value(
                application.state,
                application.catalog,
                application.object,
            )?
            .get();
            (mana_value, mana_value)
        }
        _ => unreachable!("filtered base contribution"),
    };
    current.power = Some(CheckedI64::new(power));
    current.toughness = Some(CheckedI64::new(toughness));
    Ok(())
}
