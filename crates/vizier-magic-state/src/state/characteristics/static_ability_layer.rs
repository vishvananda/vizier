//! Static grants/removal and resolved effects share layer 6 timestamp order.
use super::super::{
    CharacteristicEffectApplication, CharacteristicError, CharacteristicQuery,
    CurrentCharacteristics, MatchingStaticContribution, layer_order,
};
use super::super::{static_matching::RequiredKeyword, static_selector};
use super::{Phase, apply_one};
use crate::state::ContinuousLayer;
use vizier_content_magic::KeywordAbilityId;
use vizier_core::ObjectId;

pub(super) fn apply(
    query: &mut CharacteristicQuery<'_>,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    contributions: &[MatchingStaticContribution<'_>],
    effects: Option<&[layer_order::ApplicableEffectPart<'_>]>,
) -> Result<(), CharacteristicError> {
    // A grant that asks for a keyword depends on each effect that gives or
    // takes it (rule 613.8a). The layer runs first without such grants to
    // learn what it leaves, and then with those that apply, until the kept
    // keywords stop changing: one such grant can supply another. Each pass
    // but the last adds a keyword that a grant asks for, so there are at
    // most two more passes than such grants.
    let conditional = contributions
        .iter()
        .filter(|contribution| contribution.required_keyword.is_some())
        .count();
    if conditional == 0 {
        return run(query, object, current, contributions, effects, None);
    }
    let reads_toxic = contributions
        .iter()
        .any(|entry| entry.required_keyword == Some(RequiredKeyword::Toxic));
    let mut kept = Kept::default();
    for pass in 0..=conditional {
        let mut trial = current.clone();
        run(
            query,
            object,
            &mut trial,
            contributions,
            effects,
            Some(&kept),
        )?;
        let left = Kept {
            named: trial.keywords.iter().copied().collect(),
            toxic: reads_toxic && static_selector::has_toxic(query.catalog, &trial),
        };
        if left == kept || pass == conditional {
            *current = trial;
            break;
        }
        kept = left;
    }
    Ok(())
}

#[derive(Default, PartialEq, Eq)]
struct Kept {
    named: Vec<KeywordAbilityId>,
    toxic: bool,
}

impl Kept {
    fn contains(&self, required: RequiredKeyword) -> bool {
        match required {
            RequiredKeyword::Named(id) => self.named.contains(&id),
            RequiredKeyword::Toxic => self.toxic,
        }
    }
}

/// One pass of the layer. `kept` holds the keywords that the pass without the
/// grants that ask for one left; `None` is a layer with no such grant.
fn run(
    query: &mut CharacteristicQuery<'_>,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    contributions: &[MatchingStaticContribution<'_>],
    effects: Option<&[layer_order::ApplicableEffectPart<'_>]>,
    kept: Option<&Kept>,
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
        if contribution
            .required_keyword
            .is_some_and(|required| !kept.is_some_and(|kept| kept.contains(required)))
        {
            continue;
        }
        if vizier_content_magic::asked_only_at_declaration(&contribution.operation)
            || contribution.condition_holds(query)?
        {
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
