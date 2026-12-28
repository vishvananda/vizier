//! Static abilities that a static ability grants (rule 613.1f).
//!
//! The ability exists from layer 6, so its contributions apply in layer 6
//! and later, and it takes the later of its object's timestamp and the
//! grant's (rule 613.7). The granting ability is read without grants of its
//! own, so one walk of the permanents finds every granted ability. A card
//! that grants an ability that grants a further static change does not
//! compile.
use std::sync::Arc;

use vizier_content_magic::{AbilityDefId, AbilityKind, DefinitionCatalog, StaticOperation};
use vizier_core::ObjectId;

use super::static_matching::{LayersRead, MatchingScope};
use super::{
    CharacteristicEffectOperation, CharacteristicError, CharacteristicQuery, CharacteristicRules,
    derive_for_guard, layer_order, matching_static_contributions_for_scope, memo,
};
use crate::state::{
    GameInstanceId, MagicState, ObjectRole, StaticContributionSourceScope, Timestamp,
};

/// One instance of a granted static ability (rule 113.2c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct GrantedStatic {
    pub(super) ability: AbilityDefId,
    pub(super) timestamp: Timestamp,
}

/// The permanents of one game that have a granted static ability with a
/// contribution.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct GrantedStatics {
    /// By recipient, in object order.
    recipients: Vec<(ObjectId, Vec<GrantedStatic>)>,
    /// The recipients with a granted ability that describes other objects.
    external: Vec<ObjectId>,
}

impl GrantedStatics {
    pub(super) fn of(&self, recipient: ObjectId) -> &[GrantedStatic] {
        self.recipients
            .binary_search_by_key(&recipient, |(object, _)| *object)
            .map_or(&[], |index| self.recipients[index].1.as_slice())
    }

    /// Adds the recipients that a granted ability can supply `object` from.
    pub(super) fn add_sources(&self, sources: &mut Vec<ObjectId>, object: ObjectId) {
        let own = (!self.of(object).is_empty()).then_some(object);
        if self.external.is_empty() && own.is_none() {
            return;
        }
        sources.extend_from_slice(&self.external);
        sources.extend(own);
        sources.sort_unstable();
        sources.dedup();
    }
}

/// The granted static abilities of `game`, derived once for each state.
pub(super) fn statics(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    game: GameInstanceId,
) -> Result<Option<Arc<GrantedStatics>>, CharacteristicError> {
    if !state.has_static_ability_granters(game, catalog, rules)? {
        return Ok(None);
    }
    memo::note_board_read();
    memo::granted_statics(state, game, || collect(state, catalog, rules, game)).map(Some)
}

fn collect(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    game: GameInstanceId,
) -> Result<GrantedStatics, CharacteristicError> {
    let mut granted = GrantedStatics::default();
    let mut query = CharacteristicQuery::reference(state, catalog, rules);
    for (object, value) in state.objects_in_game(game) {
        let ObjectRole::Permanent(permanent) = &value.role else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let current = derive_for_guard(state, catalog, rules, object)?;
        let contributions = matching_static_contributions_for_scope(
            state,
            catalog,
            rules,
            object,
            &current,
            MatchingScope {
                sources: StaticContributionSourceScope::BeforePowerToughness,
                include_retained: true,
                granted: false,
                defer_keywords: false,
                layers: LayersRead::Any,
            },
        )?;
        if !contributions.iter().any(|contribution| {
            matches!(contribution.operation, StaticOperation::GrantAbility { .. })
        }) {
            continue;
        }
        // A grant that is older than a loss of all abilities is lost with
        // them (rule 613.7).
        let mut removal = layer_order::ordered_applicable_effects(state, object)?
            .iter()
            .filter(|part| {
                matches!(
                    rules.effect_operation(part.operation),
                    Some(CharacteristicEffectOperation::RemoveAllAbilities)
                )
            })
            .map(|part| part.timestamp)
            .max();
        for contribution in &contributions {
            if matches!(
                contribution.operation,
                StaticOperation::RemoveAllAbilities { .. }
            ) && contribution.condition_holds(&mut query)?
            {
                removal = removal.max(Some(contribution.timestamp));
            }
        }
        let mut instances = Vec::new();
        let mut supplies_others = false;
        for contribution in &contributions {
            let StaticOperation::GrantAbility {
                independent: false,
                ordinal,
                only_if_no_rampage: false,
            } = contribution.operation
            else {
                continue;
            };
            if removal.is_some_and(|removal| contribution.timestamp < removal) {
                continue;
            }
            let source = catalog
                .ability(contribution.source_ability)
                .ok_or(CharacteristicError::UnknownAbility)?;
            let Some((id, ability)) = catalog
                .ability_on_owner(source.owner, ordinal)
                .and_then(|id| Some((id, catalog.ability(id)?)))
            else {
                return Err(CharacteristicError::UnknownAbility);
            };
            if ability.kind != AbilityKind::Static
                || ability.static_contributions.is_empty()
                || !contribution.condition_holds(&mut query)?
            {
                continue;
            }
            supplies_others |= ability.static_contributions.iter().any(|contribution| {
                contribution.selector.object_relation
                    != vizier_content_magic::StaticObjectRelation::Source
            });
            instances.push(GrantedStatic {
                ability: id,
                timestamp: contribution.timestamp.max(permanent.battlefield_timestamp),
            });
        }
        if instances.is_empty() {
            continue;
        }
        granted.recipients.push((object, instances));
        if supplies_others {
            granted.external.push(object);
        }
    }
    granted
        .recipients
        .sort_unstable_by_key(|(object, _)| *object);
    granted.external.sort_unstable();
    Ok(granted)
}
