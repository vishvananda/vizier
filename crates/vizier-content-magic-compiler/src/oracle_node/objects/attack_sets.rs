//! Battlefield sets that attack declarations and attack history select.

use oracle_ir_grammar::model::ir;

/// A live battlefield set controlled by the active player.
pub(in crate::oracle_node) fn active_player_creatures(objects: &ir::ObjectSet) -> bool {
    matches!(objects, ir::ObjectSet::Zone { kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield), filter }
        if crate::oracle_node::filter::active_player_creatures(filter))
}

/// Selection over the active player and turn retained by delayed registration.
/// Every conjunct is required by the registered-turn runtime contract.
pub(in crate::oracle_node) fn registered_turn_nonattackers(
    objects: &ir::ObjectSet,
) -> Option<(crate::ObjectSetSelector, Vec<crate::EffectCondition>)> {
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    } = objects
    else {
        return None;
    };
    if !crate::oracle_node::filter::registered_turn_nonattackers(filter) {
        return None;
    }
    Some((
        crate::ObjectSetSelector {
            color: None,
            color_negated: false,
            region: vizier_rules::RegionKind::Battlefield,
            region_owner: None,
            permanent_types: vec![crate::PermanentType::Creature],
            controller: Some(crate::EffectRecipient::ActivePlayer),
            owner: None,
            required_subtypes: Vec::new(),
            excluded_subtypes: vec!["Wall".to_owned()],
            excluded_keywords: Vec::new(),
            nontoken: false,
            tapped: None,
            tap_history: crate::ObjectSetTapHistory::Any,
            original_expansion: None,
            exclude_source: false,
        },
        vec![
            crate::EffectCondition::ObjectContinuouslyControlledBySinceTurnStart {
                player: crate::EffectRecipient::ActivePlayer,
            },
            crate::EffectCondition::ObjectDidNotAttackThisTurn,
        ],
    ))
}

/// Decode the independent selection and history operands consumed by the
/// observed declaration destruction procedure. Selection remains live at resolution.
pub(in crate::oracle_node) fn declaration_nonattackers(
    objects: &ir::ObjectSet,
) -> Option<(crate::ObjectSetSelector, Vec<crate::EffectCondition>)> {
    use ir::ObjectFilter as F;
    use oracle_ir_grammar::model::mtg_types::CardType;
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: F::AllOf(filters),
    } = objects
    else {
        return None;
    };
    let mut creature = false;
    let mut untapped = false;
    let mut controller = false;
    let mut controlled_since = false;
    let mut nonattacker = false;
    let mut excluded = None;
    for filter in filters {
        if matches!(filter, F::CardType(CardType::Creature)) && !creature {
            creature = true;
        } else if matches!(
            filter,
            F::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::EventSubject))
        ) && !controller
        {
            controller = true;
        } else if matches!(filter, F::Not(inner) if matches!(inner.as_ref(), F::Tapped))
            && !untapped
        {
            untapped = true;
        } else if matches!(filter, F::Condition(condition) if crate::oracle_node::turn_history::candidate_did_not_attack_this_combat(condition))
            && !nonattacker
        {
            nonattacker = true;
        } else if matches!(filter, F::Not(inner) if matches!(inner.as_ref(), F::AllOf(items) if items.len() == 2 && items.iter().any(|item| matches!(item, F::CardType(CardType::Creature))) && items.iter().any(|item| matches!(item, F::Not(state) if matches!(state.as_ref(), F::State(ir::ObjectState::ControlledSinceTurnBegan))))))
            && !controlled_since
        {
            controlled_since = true;
        } else if let F::Not(inner) = filter
            && let F::Subtype(subtype) = inner.as_ref()
            && excluded.is_none()
        {
            excluded =
                Some(crate::oracle_node::vocabulary::permanent_subtype_name(subtype)?.to_owned());
        } else {
            return None;
        }
    }
    if !(creature && untapped && controller && controlled_since && nonattacker) {
        return None;
    }
    let selector = crate::ObjectSetSelector {
        color: None,
        color_negated: false,
        region: vizier_rules::RegionKind::Battlefield,
        region_owner: None,
        permanent_types: vec![crate::PermanentType::Creature],
        controller: Some(crate::EffectRecipient::ActivePlayer),
        owner: None,
        required_subtypes: Vec::new(),
        excluded_subtypes: vec![excluded?],
        excluded_keywords: Vec::new(),
        nontoken: false,
        tapped: Some(false),
        tap_history: crate::ObjectSetTapHistory::Any,
        original_expansion: None,
        exclude_source: false,
    };
    Some((
        selector,
        vec![
            crate::EffectCondition::ObjectContinuouslyControlledBySinceTurnStart {
                player: crate::EffectRecipient::ActivePlayer,
            },
            crate::EffectCondition::ObjectDidNotAttackThisTurn,
        ],
    ))
}

/// Operands supported by the deployed global historical destruction program.
/// Each conjunct contributes one independent selection or history fact.
pub(in crate::oracle_node) fn global_attack_history_selection(
    objects: &ir::ObjectSet,
) -> Option<(crate::ObjectSetSelector, Vec<crate::EffectCondition>)> {
    use oracle_ir_grammar::model::mtg_types::CardType;
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(filters),
    } = objects
    else {
        return None;
    };
    let mut creature = false;
    let mut untapped = false;
    let mut could_attack = false;
    let mut did_not_attack = false;
    for filter in filters {
        if matches!(filter, ir::ObjectFilter::CardType(CardType::Creature)) && !creature {
            creature = true;
        } else if matches!(filter, ir::ObjectFilter::Not(inner) if matches!(inner.as_ref(), ir::ObjectFilter::Tapped))
            && !untapped
        {
            untapped = true;
        } else if matches!(filter, ir::ObjectFilter::Condition(condition) if crate::oracle_node::turn_history::candidate_did_not_attack_this_turn(condition))
            && !did_not_attack
        {
            did_not_attack = true;
        } else if matches!(filter, ir::ObjectFilter::Not(inner) if matches!(inner.as_ref(), ir::ObjectFilter::AllOf(items) if items.len() == 2 && items.iter().any(|item| matches!(item, ir::ObjectFilter::State(ir::ObjectState::CouldntAttack))) && items.iter().any(|item| matches!(item, ir::ObjectFilter::CardType(CardType::Creature)))))
            && !could_attack
        {
            could_attack = true;
        } else {
            return None;
        }
    }
    // The negated conjunction is equivalent to could-attack only within
    // the separately selected creature domain.
    if !creature || !could_attack || !did_not_attack {
        return None;
    }
    let selector = crate::ObjectSetSelector {
        color: None,
        color_negated: false,
        region: vizier_rules::RegionKind::Battlefield,
        region_owner: None,
        permanent_types: vec![crate::PermanentType::Creature],
        controller: None,
        owner: None,
        required_subtypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        nontoken: false,
        tapped: untapped.then_some(false),
        tap_history: crate::ObjectSetTapHistory::Any,
        original_expansion: None,
        exclude_source: false,
    };
    Some((
        selector,
        vec![
            crate::EffectCondition::ObjectCouldAttackThisTurn,
            crate::EffectCondition::ObjectDidNotAttackThisTurn,
        ],
    ))
}

#[cfg(test)]
#[path = "../objects_attack_history_selection_tests.rs"]
mod attack_history_selection_tests;
