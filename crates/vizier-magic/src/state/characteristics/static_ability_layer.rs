//! Static grants/removal and resolved effects share layer 6 timestamp order.
use super::super::{
    CharacteristicEffectApplication, CharacteristicError, CharacteristicQuery,
    CurrentCharacteristics, MatchingStaticContribution, layer_order,
};
use super::{Phase, apply_one};
use crate::state::ContinuousLayer;
use vizier_core::ObjectId;

pub(super) fn apply(
    query: &mut CharacteristicQuery<'_>,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    contributions: &[MatchingStaticContribution<'_>],
    effects: Option<&[layer_order::ApplicableEffectPart<'_>]>,
) -> Result<(), CharacteristicError> {
    let fallback;
    let effects = if let Some(effects) = effects {
        effects
    } else {
        fallback = layer_order::ordered_applicable_effects(query.state, object)?;
        &fallback
    };
    let application = CharacteristicEffectApplication {
        state: query.state,
        catalog: query.catalog,
        rules: query.rules,
        object,
    };
    let mut pending = super::super::rules_grants::Pending::new(query.state, object);
    let mut effects = effects
        .iter()
        .filter(|effect| effect.layer == ContinuousLayer::Ability)
        .peekable();
    for contribution in contributions {
        while effects
            .peek()
            .is_some_and(|effect| effect.timestamp <= contribution.timestamp)
        {
            let effect = effects.next().expect("peeked effect");
            pending.grant_before(Some(effect.timestamp), query.catalog, current);
            application.apply_one(effect, current, None)?;
        }
        pending.grant_before(Some(contribution.timestamp), query.catalog, current);
        if contribution.condition_holds(query)? {
            apply_one(query, object, current, Phase::Ability, contribution)?;
        }
    }
    for effect in effects {
        pending.grant_before(Some(effect.timestamp), query.catalog, current);
        application.apply_one(effect, current, None)?;
    }
    pending.grant_before(None, query.catalog, current);
    Ok(())
}
