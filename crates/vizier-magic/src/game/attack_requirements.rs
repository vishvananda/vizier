//! One maximum-requirement calculation for directed attacks, mandatory attacks and goad.
use super::ATTACK_IF_ABLE;
use crate::game::MagicEngine;
use crate::game::attack_cap::{Capped, Caps, Choice};
use crate::game::attack_drag::Drags;
use crate::game::combat_companion::{self, Declared, Need};
use crate::state::{
    DefenderRef, EffectKind, ObjectReference, RuleQueryEffect, RuleQueryKind, TypedValue, ZoneKind,
    duration_active,
};
use std::collections::{BTreeMap, BTreeSet};
use vizier_content_magic::StaticRestriction;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{CombatCharge, LiveRule, ProhibitedAct};

#[derive(Default)]
struct Requirements {
    attack: usize,
    at: Vec<PlayerId>,
    /// "Attacks a player other than you if able", once for each rule.
    avoid: Vec<PlayerId>,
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
            + self
                .avoid
                .iter()
                .filter(|avoided| player_attack && **avoided != defender)
                .count()
            + self.goaders.len()
            + self
                .goaders
                .iter()
                .filter(|goader| player_attack && **goader != defender)
                .count()
    }
}

/// The limits and requirements of one attack declaration (rules 508.1c and
/// 508.1d). They are read from the permanents and effects once; any number of
/// declarations is then tested against them.
pub(in crate::game) struct AttackConditions {
    player: PlayerId,
    required: BTreeMap<ObjectId, Required>,
    /// The creatures that attack only alone.
    alone: Vec<ObjectId>,
    /// The creatures that attack only beside this many other creatures.
    accompanied: Vec<(ObjectId, Vec<Need>)>,
    /// "Attacks each combat if able", without an attack cap.
    each_combat: BTreeSet<ObjectId>,
    caps: Caps,
    /// "If it attacks, those creatures attack if able".
    drags: Drags,
    /// The requirements of players to attack with at least one creature, on
    /// this player: each attacked player that they name, or `None` for any
    /// attack, with the number of rules that state it.
    demands: Vec<(Option<PlayerId>, usize)>,
    /// The requirements that the declaration as a whole must obey.
    minimum: usize,
    /// The ways of each creature to attack for free. Empty unless the
    /// declaration is compared as one total.
    places: BTreeMap<ObjectId, Vec<Choice>>,
}

struct Required {
    requirements: Requirements,
    /// The most requirements that it obeys for free.
    maximum: usize,
    /// Its controller would pay to declare it, so it is not forced.
    has_cost: bool,
}

impl AttackConditions {
    /// `None` when the rules of a permanent cannot be read.
    pub(in crate::game) fn read(engine: &MagicEngine, player: PlayerId) -> Option<Self> {
        Self::read_required(engine, player, requirements(engine, player)?)
    }

    fn read_required(
        engine: &MagicEngine,
        player: PlayerId,
        mut required: BTreeMap<ObjectId, Requirements>,
    ) -> Option<Self> {
        let caps = Caps::read(engine)?;
        let mut alone = Vec::new();
        let mut accompanied = Vec::new();
        let mut each_combat = BTreeSet::new();
        let mut dragging = Vec::new();
        for &object in engine.objects_in(engine.location(ZoneKind::Battlefield, None)) {
            if engine.controller(object) != Some(player) {
                continue;
            }
            if crate::state::attacks_alone(
                &engine.state,
                engine.pack.catalog(),
                &engine.characteristic_rules,
                object,
            )
            .ok()?
            {
                alone.push(object);
            }
            for restriction in engine.static_restrictions(object)? {
                if let Some(need) =
                    combat_companion::need(engine, object, Declared::Attack, &restriction)
                {
                    accompanied.push((object, vec![need]));
                    continue;
                }
                match restriction {
                    StaticRestriction::AttacksEachCombatIfAble => {
                        if !caps.attackers.is_empty() {
                            // Under a cap it competes for the places with the
                            // other requirements, so it is one of them.
                            required.entry(object).or_default().attack += 1;
                        } else if engine.can_attack(object, player) && !has_cost(engine, object) {
                            each_combat.insert(object);
                        }
                    }
                    StaticRestriction::DescribedBlock {
                        act: ProhibitedAct::DragsAttackers,
                        predicate,
                        operands,
                    } => dragging.push((object, (predicate, operands))),
                    _ => {}
                }
            }
        }
        each_combat.retain(|object| accompaniable(engine, player, *object, &accompanied));
        if required.is_empty()
            && caps.attackers.is_empty()
            && caps.demands.is_empty()
            && dragging.is_empty()
        {
            return Some(Self {
                player,
                required: BTreeMap::new(),
                alone,
                accompanied,
                each_combat,
                caps,
                drags: Drags::default(),
                demands: Vec::new(),
                minimum: 0,
                places: BTreeMap::new(),
            });
        }
        Some(Self::read_required_slow(
            engine,
            player,
            required,
            caps,
            alone,
            accompanied,
            each_combat,
            &dragging,
        ))
    }

    #[cold]
    #[inline(never)]
    #[expect(
        clippy::too_many_arguments,
        reason = "outlined slow attack-requirement solver"
    )]
    fn read_required_slow(
        engine: &MagicEngine,
        player: PlayerId,
        required: BTreeMap<ObjectId, Requirements>,
        caps: Caps,
        alone: Vec<ObjectId>,
        accompanied: Vec<(ObjectId, Vec<Need>)>,
        each_combat: BTreeSet<ObjectId>,
        dragging: &[(ObjectId, crate::game::attack_drag::DragRule)],
    ) -> Self {
        let drags = Drags::read(engine, player, dragging);
        let defenders = engine.legal_defenders(player);
        let choices = defenders
            .iter()
            .map(|&defender| {
                let targets = super::super::attack_defenders::choices(engine, player, defender);
                (defender, targets)
            })
            .collect::<Vec<_>>();
        let mut demanded = BTreeMap::<Option<PlayerId>, usize>::new();
        for &(stated_by, of_controller) in &caps.demands {
            if engine
                .rules_query()
                .players_are_opponents(stated_by, player)
            {
                *demanded
                    .entry(of_controller.then_some(stated_by))
                    .or_default() += 1;
            }
        }
        let demands = demanded.into_iter().collect::<Vec<_>>();
        // Under a cap or a demand, creatures share the requirements, so the
        // declaration is compared as one total.
        let total = !caps.attackers.is_empty() || !demands.is_empty();
        let required = required
            .into_iter()
            .filter(|(object, _)| engine.controller(*object) == Some(player))
            // A creature that no declaration can accompany obeys nothing.
            .filter(|(object, _)| accompaniable(engine, player, *object, &accompanied))
            .map(|(object, requirements)| {
                let has_cost = has_cost(engine, object);
                let maximum = choices
                    .iter()
                    .map(|(defender, targets)| {
                        maximum_for_defender(
                            engine,
                            object,
                            player,
                            *defender,
                            targets,
                            &requirements,
                        )
                    })
                    .max()
                    .unwrap_or(0);
                (
                    object,
                    Required {
                        requirements,
                        maximum,
                        has_cost,
                    },
                )
            })
            .collect::<BTreeMap<_, _>>();
        let mut places = BTreeMap::new();
        if total {
            let none = Requirements::default();
            for &object in engine.objects_in(engine.location(ZoneKind::Battlefield, None)) {
                if engine.controller(object) != Some(player) {
                    continue;
                }
                let stated = required.get(&object);
                if stated.is_none() && demands.is_empty() || has_cost(engine, object) {
                    continue;
                }
                let requirements = stated.map_or(&none, |required| &required.requirements);
                let ways = ways(engine, object, player, &choices, requirements, &demands);
                if !ways.is_empty() {
                    places.insert(object, ways);
                }
            }
        }
        let minimum = if total {
            caps.most_obeyed(places.values(), &weights(&demands))
        } else {
            required
                .values()
                .filter(|required| !required.has_cost)
                .map(|required| required.maximum)
                .sum()
        };
        Self {
            player,
            required,
            alone,
            accompanied,
            each_combat,
            caps,
            drags,
            demands,
            minimum,
            places,
        }
    }

    pub(in crate::game) fn caps(&self) -> &Caps {
        &self.caps
    }

    pub(in crate::game) fn minimum(&self) -> usize {
        self.minimum
    }

    pub(in crate::game) fn demands(&self) -> &[(Option<PlayerId>, usize)] {
        &self.demands
    }

    fn total(&self) -> bool {
        !self.caps.attackers.is_empty() || !self.demands.is_empty()
    }

    /// Whether the engine accepts this declaration.
    pub(in crate::game) fn admits(
        &self,
        engine: &MagicEngine,
        declarations: &BTreeMap<ObjectId, DefenderRef>,
    ) -> bool {
        if !self.caps.admit(declarations.values())
            || (declarations.len() > 1
                && self
                    .alone
                    .iter()
                    .any(|object| declarations.contains_key(object)))
            || self.accompanied.iter().any(|(object, needs)| {
                declarations.contains_key(object)
                    && !combat_companion::met(
                        needs,
                        declarations.keys().filter(|other| *other != object),
                    )
            })
            || !self
                .each_combat
                .iter()
                .all(|object| declarations.contains_key(object))
            || !self
                .drags
                .obeyed(declarations, &self.caps, &self.alone, &self.accompanied)
        {
            return false;
        }
        let obeys = |object: ObjectId, required: &Required| {
            obeyed(
                engine,
                object,
                self.player,
                declarations.get(&object),
                &required.requirements,
            )
        };
        if self.total() {
            let creatures = self
                .required
                .iter()
                .map(|(&object, required)| obeys(object, required))
                .sum::<usize>();
            let players = self
                .demands
                .iter()
                .filter(|(named, _)| {
                    declarations
                        .values()
                        .any(|target| meets(engine, self.player, *named, target))
                })
                .map(|(_, count)| count)
                .sum::<usize>();
            return creatures + players >= self.minimum;
        }
        self.required.iter().all(|(&object, required)| {
            if declarations.contains_key(&object) {
                // A requirement never makes a player pay, but the player may
                // pay to attack a defender that charges for it (508.1d).
                obeys(object, required) >= required.maximum
            } else {
                required.maximum == 0 || required.has_cost
            }
        })
    }

    /// Whether no accepted declaration leaves this creature out.
    pub(in crate::game) fn must_attack(&self, object: ObjectId) -> bool {
        if self.each_combat.contains(&object) {
            return true;
        }
        if !self.total() {
            return self
                .required
                .get(&object)
                .is_some_and(|required| required.maximum != 0 && !required.has_cost);
        }
        self.places.get(&object).is_some_and(|own| {
            !own.is_empty()
                && self.caps.most_obeyed(
                    self.places
                        .iter()
                        .filter(|(other, _)| **other != object)
                        .map(|(_, ways)| ways),
                    &weights(&self.demands),
                ) < self.minimum
        })
    }

    /// The requirements that the creature obeys by attacking `target` for
    /// free.
    pub(in crate::game) fn count(
        &self,
        engine: &MagicEngine,
        object: ObjectId,
        target: &DefenderRef,
    ) -> usize {
        self.required.get(&object).map_or(0, |required| {
            if !super::super::combat_attack_payment::target_cost(engine, object, target)
                .is_ok_and(CombatCharge::is_nothing)
            {
                return 0;
            }
            obeyed(
                engine,
                object,
                self.player,
                Some(target),
                &required.requirements,
            )
        })
    }
}

/// Whether the creatures that can attack hold the companions that `object`
/// needs.
fn accompaniable(
    engine: &MagicEngine,
    player: PlayerId,
    object: ObjectId,
    accompanied: &[(ObjectId, Vec<Need>)],
) -> bool {
    let mut restricted = accompanied
        .iter()
        .filter(|(other, _)| *other == object)
        .peekable();
    if restricted.peek().is_none() {
        return true;
    }
    let others = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .filter(|other| {
            // A requirement never makes a player pay for the companion.
            **other != object && engine.can_attack(**other, player) && !has_cost(engine, **other)
        })
        .collect::<Vec<_>>();
    restricted.all(|(_, needs)| combat_companion::met(needs, others.iter().copied()))
}

fn has_cost(engine: &MagicEngine, object: ObjectId) -> bool {
    super::super::combat_attack_payment::attacker_has_cost(engine, object)
        .is_ok_and(|has_cost| has_cost)
}

#[cfg(test)]
pub(super) fn satisfied(
    engine: &MagicEngine,
    player: PlayerId,
    declarations: &BTreeMap<ObjectId, DefenderRef>,
) -> bool {
    AttackConditions::read(engine, player)
        .is_some_and(|conditions| conditions.admits(engine, declarations))
}

/// The requirements of each creature, from the effects, the attachments, the
/// printed statics and the live rules.
fn requirements(
    engine: &MagicEngine,
    player: PlayerId,
) -> Option<BTreeMap<ObjectId, Requirements>> {
    let mut required = BTreeMap::<ObjectId, Requirements>::new();
    if !engine.state.effects().is_empty() {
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
                        for object in
                            engine.objects_in(engine.location(ZoneKind::Battlefield, None))
                        {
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
            return None;
        };
        let Ok(stated) = crate::state::static_combat_requirements(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            *object,
        ) else {
            return None;
        };
        for (rule, controller) in super::super::live_rules::requirements(engine, *object, |rule| {
            matches!(
                rule,
                LiveRule::AttacksIfAble
                    | LiveRule::AttacksControllerIfAble
                    | LiveRule::AttacksOtherThanControllerIfAble
            )
        }) {
            let requirements = required.entry(*object).or_default();
            match (rule, controller) {
                (LiveRule::AttacksIfAble, _) => requirements.attack += 1,
                (LiveRule::AttacksControllerIfAble, Some(controller)) => {
                    requirements.at.push(controller);
                }
                (LiveRule::AttacksOtherThanControllerIfAble, Some(controller)) => {
                    requirements.avoid.push(controller);
                }
                (
                    LiveRule::CantAttack
                    | LiveRule::BlocksIfAble
                    | LiveRule::DoesNotUntap
                    | LiveRule::AssignsDamageByToughness
                    | LiveRule::CantBeBlocked
                    | LiveRule::IgnoresDefender
                    | LiveRule::MustBeBlocked
                    | LiveRule::MustBeBlockedByAllAble
                    | LiveRule::BlocksCapturedIfAble
                    | LiveRule::CantBeBlockedByDescribed
                    | LiveRule::CantAttackController
                    | LiveRule::CantAttackControllerOrPlaneswalkers
                    | LiveRule::CantAttackControllerOrPermanents
                    | LiveRule::AttacksCapturedPlayerIfAble
                    | LiveRule::ShroudIgnoredByCapturedPlayer
                    | LiveRule::AssignsDamageAsUnblocked
                    | LiveRule::CantBeTargetedByOpponents
                    | LiveRule::CantAttackCapturedPlayer
                    | LiveRule::CantBeSacrificedByCapturedPlayer
                    | LiveRule::CantAttackDescribed,
                    _,
                )
                | (
                    LiveRule::AttacksControllerIfAble | LiveRule::AttacksOtherThanControllerIfAble,
                    None,
                ) => {}
            }
        }
        for attacked in super::super::live_rules::attacked_players(engine, *object) {
            required.entry(*object).or_default().at.push(attacked);
        }
        if !stated.goaders.is_empty() {
            required
                .entry(*object)
                .or_default()
                .goaders
                .extend(stated.goaders);
        }
        if !hosts.is_empty() {
            required
                .entry(*object)
                .or_default()
                .at
                .extend(hosts.into_iter().filter_map(|host| engine.controller(host)));
        }
    }
    Some(required)
}

/// How many requirements of the creature its declaration obeys.
fn obeyed(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
    declaration: Option<&DefenderRef>,
    requirements: &Requirements,
) -> usize {
    declaration
        .filter(|declared| engine.can_attack_target(object, player, declared))
        .and_then(|declared| {
            super::super::attack_defenders::defending_player(engine, player, declared).map(
                |defender| requirements.score(defender, matches!(declared, DefenderRef::Player(_))),
            )
        })
        .unwrap_or(0)
}

/// The ways of the creature to attack for free, with what each obeys.
fn ways(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
    choices: &[(PlayerId, Vec<DefenderRef>)],
    requirements: &Requirements,
    demands: &[(Option<PlayerId>, usize)],
) -> Vec<Choice> {
    let mut ways = Vec::new();
    for (defender, targets) in choices {
        for target in targets {
            let gain = requirements.score(*defender, matches!(target, DefenderRef::Player(_)));
            let met = demands
                .iter()
                .enumerate()
                .filter(|(_, (named, _))| meets(engine, player, *named, target))
                .fold(0_u32, |met, (bit, _)| met | (1 << bit));
            if let Some(place) = Capped::of(target)
                && (gain != 0 || met != 0)
                && free(engine, object, player, target)
            {
                ways.push(Choice {
                    place,
                    gain,
                    meets: met,
                });
            }
        }
    }
    ways
}

fn weights(demands: &[(Option<PlayerId>, usize)]) -> Vec<usize> {
    demands.iter().map(|(_, count)| *count).collect()
}

/// Whether attacking `target` meets a demand to attack `named`: that player
/// or one of their planeswalkers, or anyone without a name.
fn meets(
    engine: &MagicEngine,
    player: PlayerId,
    named: Option<PlayerId>,
    target: &DefenderRef,
) -> bool {
    named.is_none_or(|named| {
        !matches!(target, DefenderRef::Battle(_))
            && super::super::attack_defenders::defending_player(engine, player, target)
                == Some(named)
    })
}

/// An attack that a defender charges for is not a required one.
fn free(engine: &MagicEngine, object: ObjectId, player: PlayerId, target: &DefenderRef) -> bool {
    engine.can_attack_target(object, player, target)
        && super::super::combat_attack_payment::target_cost(engine, object, target)
            .is_ok_and(CombatCharge::is_nothing)
}

fn maximum_for_defender(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
    defender: PlayerId,
    targets: &[DefenderRef],
    requirements: &Requirements,
) -> usize {
    if free(engine, object, player, &DefenderRef::Player(defender)) {
        return requirements.score(defender, true);
    }
    let other_score = requirements.score(defender, false);
    if other_score != 0
        && targets
            .iter()
            .any(|target| free(engine, object, player, target))
    {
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
            avoid: Vec::new(),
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
