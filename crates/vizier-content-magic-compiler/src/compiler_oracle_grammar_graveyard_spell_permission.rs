//! Recognize the printed once-per-own-turn permanent-spell permission without
//! treating it as an always-on cast gate or a change to the spell's cost.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ControllerGraveyardCast {
    pub(super) maximum_mana_value: u16,
}

#[cfg(test)]
pub(super) fn classify(ability: &ir::Ability) -> Option<ControllerGraveyardCast> {
    use ir::{Ability, PlayerRef, PlayerSet};

    let Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Players(PlayerSet::One(PlayerRef::AbilityController)),
        changes,
    } = ability
    else {
        return None;
    };
    let [ir::Change::PlayerRule(rule)] = changes.as_slice() else {
        return None;
    };
    classify_rule(rule)
}

pub(super) fn classify_rule(rule: &ir::PlayerRule) -> Option<ControllerGraveyardCast> {
    use ir::{CardPlayAction, EventZone, ObjectFilter, PlayerRef, PlayerSet};

    let ir::PlayerRule::PlayPermission {
        cards:
            ir::ObjectSet::Zone {
                scope:
                    ir::ZoneScope::Players {
                        players: PlayerSet::One(PlayerRef::Affected),
                        zone: EventZone::Graveyard,
                    },
                kind: ir::ObjectKind::Card,
                filter: ObjectFilter::Any,
            },
        origins,
        action: CardPlayAction::CastSpell,
        filter: ObjectFilter::AllOf(filters),
        terms: Some(terms),
        cast_effects: None,
        counter_payment: None,
    } = rule
    else {
        return None;
    };
    if origins.0 != [EventZone::Graveyard] {
        return None;
    }
    let ir::PlayTerms {
        limit: Some(ir::PlayLimit::EachTurn(1)),
        during: Some(PlayerSet::One(PlayerRef::AbilityController)),
        cost: ir::PlayCost::Normal,
        spend_as: None,
        into_exile: false,
        condition: None,
        effects,
        flash: false,
        may_look: false,
        then: None,
        face_down: None,
        cast_filter: None,
    } = terms.as_ref()
    else {
        return None;
    };
    if !effects.is_empty() {
        return None;
    }
    // The AST uses the permanent-card classes, including lands. The action
    // is explicitly CastSpell, so a land play cannot consume this permission.
    let [
        ObjectFilter::AnyOf(types),
        ObjectFilter::Property {
            property: ir::Property::ManaValue,
            test:
                ir::NumberTest::Compare {
                    comparison: ir::Comparison::LessOrEqual,
                    value: ir::Expr::Constant(maximum),
                },
        },
    ] = filters.as_slice()
    else {
        return None;
    };
    let permanent_types = [
        CardType::Artifact,
        CardType::Battle,
        CardType::Creature,
        CardType::Enchantment,
        CardType::Land,
        CardType::Planeswalker,
    ];
    (types.len() == permanent_types.len()
        && permanent_types.iter().all(|required| {
            types.iter().any(
                |filter| matches!(filter, ObjectFilter::CardType(actual) if std::mem::discriminant(actual) == std::mem::discriminant(required)),
            )
        }))
    .then_some(ControllerGraveyardCast {
        maximum_mana_value: u16::try_from(*maximum).ok()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actual_lurrus_spells_normal_cost_rules_and_each_own_turn_limit() {
        let source = include_str!("testdata/lurrus-static-cast-ability-s240.json");
        let exact: ir::Ability = serde_json::from_str(source).unwrap();
        assert_eq!(
            classify(&exact),
            Some(ControllerGraveyardCast {
                maximum_mana_value: 2
            })
        );
        for change in [
            ("\"EachTurn\": 1", "\"EachTurn\": 2"),
            ("\"EachTurn\": 1", "\"Total\": 1"),
            ("\"cost\": \"Normal\"", "\"cost\": \"Free\""),
            ("\"flash\": false", "\"flash\": true"),
            ("\"action\": \"CastSpell\"", "\"action\": \"PlayLand\""),
            ("\"LessOrEqual\"", "\"Less\""),
        ] {
            assert!(source.contains(change.0));
            let mutated = source.replace(change.0, change.1);
            match serde_json::from_str::<ir::Ability>(&mutated) {
                Ok(other) => assert!(classify(&other).is_none(), "{change:?}"),
                Err(error) => panic!("invalid test mutation {change:?}: {error}"),
            }
        }
    }
}
