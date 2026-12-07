//! One maximum-requirement calculation for directed attacks, mandatory attacks and goad.
use super::{ATTACK_IF_ABLE, MagicEngine};
use crate::state::{
    DefenderRef, EffectKind, ObjectReference, RuleQueryEffect, RuleQueryKind, TypedValue, ZoneKind,
    duration_active,
};
use std::collections::{BTreeMap, BTreeSet};
use vizier_core::{ObjectId, PlayerId};

#[derive(Default)]
struct Requirements {
    attack: usize,
    at: Vec<PlayerId>,
    goaders: BTreeSet<PlayerId>,
}

impl Requirements {
    fn score(&self, defender: PlayerId, player_attack: bool) -> usize {
        self.attack
            + self
                .at
                .iter()
                .filter(|required| player_attack && **required == defender)
                .count()
            + self.goaders.len()
            + self
                .goaders
                .iter()
                .filter(|goader| player_attack && **goader != defender)
                .count()
    }
}

pub(super) fn satisfied(
    engine: &MagicEngine,
    player: PlayerId,
    declarations: &BTreeMap<ObjectId, crate::state::DefenderRef>,
) -> bool {
    let mut required = BTreeMap::<ObjectId, Requirements>::new();
    for (_, effect) in engine.state.active_effects() {
        if !duration_active(&engine.state, &effect.duration) {
            continue;
        }
        let EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Requirement,
            query,
            ..
        }) = &effect.kind
        else {
            continue;
        };
        if *query == ATTACK_IF_ABLE {
            match effect.captured.as_slice() {
                [
                    TypedValue::Object(ObjectReference::Live(object)),
                    TypedValue::Player(target),
                ] => {
                    required.entry(*object).or_default().at.push(*target);
                }
                [TypedValue::Object(ObjectReference::Live(object))] => {
                    required.entry(*object).or_default().attack += 1;
                }
                [TypedValue::Player(controller)] if *controller == player => {
                    for object in engine.objects_in(engine.location(ZoneKind::Battlefield, None)) {
                        required.entry(*object).or_default().attack += 1;
                    }
                }
                _ => {}
            }
        } else if *query == crate::game::goad_requirement::GOAD
            && let ([TypedValue::Object(ObjectReference::Live(object))], Some(goader)) =
                (effect.captured.as_slice(), effect.controller)
        {
            required.entry(*object).or_default().goaders.insert(goader);
        }
    }
    for object in engine.objects_in(engine.location(ZoneKind::Battlefield, None)) {
        if engine.controller(*object) != Some(player) {
            continue;
        }
        let Ok(hosts) = crate::state::attached_attack_requirement_objects(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            *object,
            Some(player),
        ) else {
            return false;
        };
        if !hosts.is_empty() {
            required
                .entry(*object)
                .or_default()
                .at
                .extend(hosts.into_iter().filter_map(|host| engine.controller(host)));
        }
    }
    let defenders = engine.legal_defenders(player);
    required.into_iter().all(|(object, requirements)| {
        if engine.controller(object) != Some(player) {
            return true;
        }
        let declaration = declarations.get(&object);
        let maximum = defenders
            .iter()
            .map(|&candidate| {
                maximum_for_defender(engine, object, player, candidate, &requirements)
            })
            .max()
            .unwrap_or(0);
        if declaration.is_none() {
            return maximum == 0
                || super::super::combat_attack_payment::attacker_has_cost(engine, object)
                    .is_ok_and(|has_cost| has_cost);
        }
        let actual = declaration
            .filter(|declared| engine.can_attack_target(object, player, declared))
            .and_then(|declared| {
                super::super::attack_defenders::defending_player(engine, player, declared).map(
                    |defender| {
                        requirements.score(defender, matches!(declared, DefenderRef::Player(_)))
                    },
                )
            })
            .unwrap_or(0);
        actual == maximum
    })
}

fn maximum_for_defender(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
    defender: PlayerId,
    requirements: &Requirements,
) -> usize {
    if engine.can_attack_target(object, player, &DefenderRef::Player(defender)) {
        return requirements.score(defender, true);
    }
    let other_score = requirements.score(defender, false);
    if other_score != 0 && engine.can_attack_defender(object, player, defender) {
        return other_score;
    }
    0
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn conflicting_directed_requirements_maximize_satisfied_instances() {
        let a = PlayerId(1);
        let b = PlayerId(2);
        let c = PlayerId(3);
        let mut requirements = Requirements {
            attack: 1,
            at: vec![b, b, c],
            goaders: BTreeSet::new(),
        };
        assert_eq!(requirements.score(b, true), 3);
        assert_eq!(requirements.score(c, true), 2);
        // Attacking a planeswalker does not attack its controller.
        assert_eq!(requirements.score(b, false), 1);
        requirements.goaders.insert(b);
        assert_eq!(requirements.score(b, true), requirements.score(c, true));
        requirements.at.push(c);
        assert!(requirements.score(c, true) > requirements.score(b, true));
        assert_eq!(requirements.score(a, false), 2);
    }
}
