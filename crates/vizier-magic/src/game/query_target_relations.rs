//! The relations that a target group states beside the condition of each
//! target, read over the candidates as they are offered and over the chosen
//! targets as the ability resolves (rules 601.2c and 608.2b).

use super::evaluator::{QualityValue, RuntimeQueries};
use super::query::RulesQuery;
use super::{PendingTargetGroup, Target};
use crate::state::ObjectReference;
use std::collections::BTreeMap;
use vizier_content_magic::{TargetPredicate, TargetPredicateInput, TargetRelation, TargetTotal};
use vizier_engine::target_relation::{TargetGroupRelation, TargetGroupRule, can_satisfy};
use vizier_rules::ObjectQuality;

/// The relations of one group, from the outside in. A group of one
/// controller or one owner is offered as candidate partitions, so only its
/// resolution reads it here.
pub(in crate::game) fn stated(
    mut predicate: &TargetPredicate,
) -> impl Iterator<Item = &TargetRelation<TargetPredicateInput>> {
    std::iter::from_fn(move || {
        while let TargetPredicate::SameController(inner)
        | TargetPredicate::SameOwner(inner)
        | TargetPredicate::UpToCount { inner, .. }
        | TargetPredicate::Related { inner, .. } = predicate
        {
            let outer = predicate;
            predicate = inner;
            if let TargetPredicate::Related { relation, .. } = outer {
                return Some(relation);
            }
        }
        None
    })
}

/// Whether the group of a chosen or offered target must have one controller
/// or one owner, as the values that it must share.
pub(in crate::game) fn shared_player(mut predicate: &TargetPredicate) -> Option<SharedPlayer> {
    while let TargetPredicate::Related { inner, .. } | TargetPredicate::UpToCount { inner, .. } =
        predicate
    {
        predicate = inner;
    }
    if let TargetPredicate::SameController(_) = predicate {
        return Some(SharedPlayer::Controller);
    }
    matches!(predicate, TargetPredicate::SameOwner(_)).then_some(SharedPlayer::Owner)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::game) enum SharedPlayer {
    Controller,
    Owner,
}

impl RulesQuery<'_> {
    /// The relation that a chosen answer must hold, with what each of
    /// `targets` contributes to it. `limit` is the number that a computed
    /// limit reads; without one no target fits.
    pub(in crate::game) fn target_relation(
        &self,
        relation: &TargetRelation<TargetPredicateInput>,
        targets: &[Target],
        limit: impl FnOnce(&TargetPredicateInput) -> Option<i64>,
    ) -> TargetGroupRelation<Target> {
        use TargetRelation as Relation;
        let rule = match relation {
            Relation::DifferentNames
            | Relation::DifferentControllers
            | Relation::DifferentOwners
            | Relation::DifferentManaValues
            | Relation::DifferentPowers => TargetGroupRule::Distinct,
            Relation::SharedCardType | Relation::SharedCreatureType => TargetGroupRule::Shared,
            Relation::OneOfEachCardType | Relation::OneOfEachColor => TargetGroupRule::OnePerKey,
            Relation::TotalAtMost { limit: stated, .. } => {
                TargetGroupRule::TotalAtMost(match stated {
                    vizier_content_magic::TargetLimit::Constant(value) => i64::from(*value),
                    vizier_content_magic::TargetLimit::Input(input) => {
                        limit(input).unwrap_or(i64::MIN)
                    }
                })
            }
            Relation::ControlledByTargetPlayer { target_group } => {
                return self.controlled_by_chosen(u32::from(*target_group), targets);
            }
            Relation::SharesTypeWithTargets {
                target_group,
                permanent,
                listed,
            } => {
                let types = (*permanent, *listed);
                return self.types_of_chosen(u32::from(*target_group), types, targets);
            }
            Relation::AttachedToTargets { target_group } => {
                return self.hosts_of_chosen(u32::from(*target_group), targets);
            }
            Relation::AtMostTargets {
                target_group,
                number,
            } => {
                return self.numbers_of_chosen(u32::from(*target_group), *number, targets);
            }
            // The offer reads this as its bounds. The player test of
            // `AtAnnouncement` is that of each target.
            Relation::ExactCount(_) | Relation::AdditionalPerKick | Relation::AtAnnouncement => {
                TargetGroupRule::TotalAtMost(i64::MAX)
            }
            Relation::OtherThanTargets { target_group } => {
                return TargetGroupRelation {
                    rule: TargetGroupRule::OtherThanGroup(u32::from(*target_group)),
                    members: Vec::new(),
                };
            }
        };
        // Values of a printed quality take the next number as they appear.
        let mut numbers = BTreeMap::<QualityValue, i64>::new();
        let members = targets
            .iter()
            .map(|target| {
                let values = match target {
                    // A player is its own controller and owner and has
                    // no other value here.
                    Target::Player(player) => matches!(
                        relation,
                        Relation::DifferentControllers | Relation::DifferentOwners
                    )
                    .then(|| i64::from(player.0))
                    .into_iter()
                    .collect(),
                    Target::Object(object) => self.relation_values(
                        relation,
                        &ObjectReference::Live(*object),
                        &mut numbers,
                    ),
                };
                (*target, values)
            })
            .collect();
        TargetGroupRelation { rule, members }
    }

    /// The player that a chosen target stands for in "that player": the
    /// player, the controller of a permanent or spell, or the owner of a card
    /// that no player controls (rule 108.4).
    pub(in crate::game) fn target_seat(&self, target: Target) -> Option<vizier_core::PlayerId> {
        match target {
            Target::Player(player) => Some(player),
            Target::Object(object) => self
                .current_controller(object)
                .ok()
                .flatten()
                .or_else(|| self.owner(object)),
        }
    }

    /// The seat of each of `targets`, and of each player and permanent that
    /// the earlier group can choose.
    fn controlled_by_chosen(&self, group: u32, targets: &[Target]) -> TargetGroupRelation<Target> {
        let battlefield = self.location(crate::state::ZoneKind::Battlefield, None);
        let permanents = self
            .objects_in(battlefield)
            .iter()
            .copied()
            .map(Target::Object);
        let named = self
            .players_in_apnap_order_iter()
            .map(Target::Player)
            .chain(permanents);
        let mut members = BTreeMap::new();
        for target in named.chain(targets.iter().copied()) {
            let player = self.target_seat(target);
            members.insert(target, player.map(|player| i64::from(player.0)));
        }
        TargetGroupRelation {
            rule: TargetGroupRule::ControlledByChosenOf(group),
            members: members
                .into_iter()
                .map(|(target, value)| (target, value.into_iter().collect()))
                .collect(),
        }
    }

    /// The number of each permanent that the earlier group can choose and of
    /// each of `targets`.
    fn numbers_of_chosen(
        &self,
        group: u32,
        number: TargetTotal,
        targets: &[Target],
    ) -> TargetGroupRelation<Target> {
        let battlefield = self.location(crate::state::ZoneKind::Battlefield, None);
        let members = self
            .objects_in(battlefield)
            .iter()
            .copied()
            .map(Target::Object)
            .chain(targets.iter().copied())
            .map(|target| {
                let value = match target {
                    Target::Player(_) => None,
                    Target::Object(object) => {
                        self.target_number(&ObjectReference::Live(object), number)
                    }
                };
                (target, value.into_iter().collect())
            })
            .collect::<BTreeMap<_, Vec<_>>>();
        TargetGroupRelation {
            rule: TargetGroupRule::AtMostChosenOf(group),
            members: members.into_iter().collect(),
        }
    }

    /// The power, toughness or mana value of an object.
    pub(in crate::game) fn target_number(
        &self,
        object: &ObjectReference,
        number: TargetTotal,
    ) -> Option<i64> {
        match number {
            TargetTotal::Power => self.object_power(object),
            TargetTotal::Toughness => self.object_toughness(object),
            TargetTotal::ManaValue => self.object_mana_value(object),
        }
    }

    /// The types of each permanent that the earlier group can choose and of
    /// each of `targets`. The rule reads a shared value, as it does a seat.
    fn types_of_chosen(
        &self,
        group: u32,
        types: (bool, u8),
        targets: &[Target],
    ) -> TargetGroupRelation<Target> {
        let battlefield = self.location(crate::state::ZoneKind::Battlefield, None);
        let members = self
            .objects_in(battlefield)
            .iter()
            .copied()
            .map(Target::Object)
            .chain(targets.iter().copied())
            .map(|target| {
                let types = match target {
                    Target::Player(_) => Vec::new(),
                    Target::Object(object) => {
                        self.shared_types(&ObjectReference::Live(object), types)
                    }
                };
                (target, types)
            })
            .collect::<BTreeMap<_, _>>();
        TargetGroupRelation {
            rule: TargetGroupRule::ControlledByChosenOf(group),
            members: members.into_iter().collect(),
        }
    }

    /// The host of each permanent that is attached to one, and each other
    /// permanent itself, so that the rule reads a shared value. An object
    /// is not attached to itself: the slot also asks for another target.
    fn hosts_of_chosen(&self, group: u32, targets: &[Target]) -> TargetGroupRelation<Target> {
        let battlefield = self.location(crate::state::ZoneKind::Battlefield, None);
        // Each object takes the next number as it appears.
        let mut numbers = BTreeMap::new();
        let members = self
            .objects_in(battlefield)
            .iter()
            .copied()
            .map(Target::Object)
            .chain(targets.iter().copied())
            .map(|target| {
                let values = match target {
                    Target::Player(_) => Vec::new(),
                    Target::Object(object) => {
                        let host = self.attached_object(object).unwrap_or(object);
                        let next = i64::try_from(numbers.len()).unwrap_or(i64::MAX);
                        vec![*numbers.entry(host).or_insert(next)]
                    }
                };
                (target, values)
            })
            .collect::<BTreeMap<_, _>>();
        TargetGroupRelation {
            rule: TargetGroupRule::ControlledByChosenOf(group),
            members: members.into_iter().collect(),
        }
    }

    /// The card types of an object, or its permanent types alone.
    pub(in crate::game) fn shared_types(
        &self,
        object: &ObjectReference,
        (permanent, listed): (bool, u8),
    ) -> Vec<i64> {
        use vizier_content_magic::PermanentType as Kind;
        let registry = &self.pack.catalog().registries.card_types;
        // The listed types, when the rule names some (rule 205.2a).
        let named = [
            (Kind::Artifact, "Artifact"),
            (Kind::Creature, "Creature"),
            (Kind::Enchantment, "Enchantment"),
            (Kind::Land, "Land"),
            (Kind::Planeswalker, "Planeswalker"),
        ]
        .into_iter()
        .filter(|(kind, _)| listed & (1 << *kind as u8) != 0)
        .filter_map(|(_, name)| registry.id_for(name))
        .collect::<Vec<_>>();
        let kindred = permanent
            .then(|| self.pack.catalog().registries.card_types.id_for("Kindred"))
            .flatten();
        self.object_qualities(object, ObjectQuality::CardType)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|value| {
                if let QualityValue::CardType(card_type) = value
                    && Some(card_type) != kindred
                    && (listed == 0 || named.contains(&card_type))
                {
                    Some(i64::from(card_type.index()))
                } else {
                    None
                }
            })
            .collect()
    }

    /// What a player shares or does not share with the other targets.
    pub(in crate::game) fn shared_player_relation(
        &self,
        shared: SharedPlayer,
        targets: &[Target],
    ) -> TargetGroupRelation<Target> {
        let members = targets
            .iter()
            .map(|target| {
                let player = match target {
                    Target::Player(player) => Some(*player),
                    Target::Object(object) => match shared {
                        SharedPlayer::Controller => self.current_controller(*object).ok().flatten(),
                        SharedPlayer::Owner => self.owner(*object),
                    },
                };
                let values = player.map(|player| i64::from(player.0));
                (*target, values.into_iter().collect())
            })
            .collect();
        TargetGroupRelation {
            rule: TargetGroupRule::Shared,
            members,
        }
    }

    fn relation_values(
        &self,
        relation: &TargetRelation<TargetPredicateInput>,
        object: &ObjectReference,
        numbers: &mut BTreeMap<QualityValue, i64>,
    ) -> Vec<i64> {
        use TargetRelation as Relation;
        let mut quality = |quality| {
            self.object_qualities(object, quality)
                .unwrap_or_default()
                .into_iter()
                .map(|value| {
                    let next = i64::try_from(numbers.len()).unwrap_or(i64::MAX);
                    *numbers.entry(value).or_insert(next)
                })
                .collect::<Vec<_>>()
        };
        match relation {
            Relation::DifferentNames => quality(ObjectQuality::Name),
            Relation::OneOfEachColor => quality(ObjectQuality::Color),
            Relation::SharedCardType | Relation::OneOfEachCardType => {
                quality(ObjectQuality::CardType)
            }
            Relation::SharedCreatureType => quality(ObjectQuality::CreatureType),
            Relation::DifferentControllers => self
                .object_controller(object)
                .map(|player| i64::from(player.0))
                .into_iter()
                .collect(),
            Relation::DifferentOwners => self
                .object_owner(object)
                .map(|player| i64::from(player.0))
                .into_iter()
                .collect(),
            Relation::DifferentManaValues => self.object_mana_value(object).into_iter().collect(),
            Relation::DifferentPowers => self.object_power(object).into_iter().collect(),
            Relation::TotalAtMost { property, .. } => {
                vec![self.target_number(object, *property).unwrap_or(0)]
            }
            Relation::OtherThanTargets { .. }
            | Relation::ControlledByTargetPlayer { .. }
            | Relation::SharesTypeWithTargets { .. }
            | Relation::AttachedToTargets { .. }
            | Relation::AtMostTargets { .. }
            | Relation::ExactCount(_)
            | Relation::AdditionalPerKick
            | Relation::AtAnnouncement => Vec::new(),
        }
    }
}

/// Drop the candidates that no answer can hold, and every candidate when no
/// answer of the least size exists.
pub(in crate::game) fn restrict(offer: &mut PendingTargetGroup) {
    let minimum = usize::try_from(offer.minimum).unwrap_or(usize::MAX);
    for relation in &offer.relations {
        // A total of values none of which is negative admits no member that
        // exceeds it alone.
        if let TargetGroupRule::TotalAtMost(limit) = relation.rule
            && relation
                .members
                .iter()
                .all(|(_, values)| values.iter().all(|value| *value >= 0))
        {
            let over = relation
                .members
                .iter()
                .filter(|(_, values)| values.first().is_some_and(|value| *value > limit))
                .map(|(target, _)| *target)
                .collect::<std::collections::BTreeSet<_>>();
            offer.legal_targets.retain(|target| !over.contains(target));
        }
    }
    let legal = offer
        .legal_targets
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    let mut possible = true;
    for relation in &mut offer.relations {
        // These members also name what another group can choose.
        if relation.rule.named_group().is_some() {
            continue;
        }
        relation
            .members
            .retain(|(target, _)| legal.contains(target));
        let values = relation
            .members
            .iter()
            .map(|(_, values)| values.as_slice())
            .collect::<Vec<_>>();
        possible &= can_satisfy(relation.rule, &values, minimum);
    }
    if !possible {
        offer.legal_targets.clear();
        for relation in &mut offer.relations {
            relation.members.clear();
        }
    }
}
