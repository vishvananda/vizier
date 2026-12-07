//! Enchant predicates beyond the unconditional host categories.

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType, SuperType},
};

use crate::{
    GrantedKeyword, ManaColor, NumberExpr, PermanentType, StaticPermanentSelector,
    TargetSpecComparison, TargetSpecControllerRelation, TargetSpecNumericComparison,
    TargetSpecNumericValue, TargetSpecObjectRole, TargetSpecPredicate,
};

use super::{color, target_move};

#[derive(Clone, Copy)]
pub(in super::super) enum QualifiedHost {
    Nonland,
    NonbasicLand,
    SnowLandYouControl,
    ByOpponent(PermanentType),
    Opponent,
    Subtype(&'static str),
    SubtypeYouControl(&'static str),
    AnyTypes(PermanentType, PermanentType, Option<PermanentType>),
    TypeOrSubtype(PermanentType, &'static str),
    ArtifactCreature,
    CreaturePower(i64),
    ManaValue(PermanentType, i64),
    CreatureWithAnotherAura,
    CreatureWithoutFlying,
    NonCommanderCreature,
    CreatureWithoutSubtype(&'static str),
    LegendaryCreature,
    CreatureColor(ManaColor, bool),
    CreatureColors(ManaColor, ManaColor),
}

impl QualifiedHost {
    pub(in super::super) fn from_ast(hosts: &ir::EnchantHosts) -> Option<Self> {
        use ir::{EnchantHosts, ObjectFilter as Filter, PlayerRef, PlayerSet};
        let filter = match hosts {
            EnchantHosts::Players(PlayerSet::OpponentsOf(PlayerRef::AbilityController)) => {
                return Some(Self::Opponent);
            }
            EnchantHosts::Permanents(filter) => filter,
            _ => return None,
        };
        match filter {
            Filter::Not(inner) if matches!(inner.as_ref(), Filter::CardType(CardType::Land)) => {
                Some(Self::Nonland)
            }
            Filter::Subtype(kind) => {
                Some(Self::Subtype(target_move::permanent_subtype_label(kind)?))
            }
            Filter::AnyOf(filters) => Self::type_union(filters),
            Filter::AllOf(filters) => Self::qualified(filters),
            _ => None,
        }
    }

    fn type_union(filters: &[ir::ObjectFilter]) -> Option<Self> {
        use ir::ObjectFilter as Filter;
        if let [Filter::CardType(kind), Filter::Subtype(subtype)]
        | [Filter::Subtype(subtype), Filter::CardType(kind)] = filters
        {
            return Some(Self::TypeOrSubtype(
                target_move::permanent_type(kind)?,
                target_move::permanent_subtype_label(subtype)?,
            ));
        }
        let (first, second, third) = match filters {
            [first, second] => (first, second, None),
            [first, second, third] => (first, second, Some(target_move::type_filter(third)?)),
            _ => return None,
        };
        let first = target_move::type_filter(first)?;
        let second = target_move::type_filter(second)?;
        if first == second || third == Some(first) || third == Some(second) {
            return None;
        }
        Some(Self::AnyTypes(first, second, third))
    }

    fn qualified(filters: &[ir::ObjectFilter]) -> Option<Self> {
        use ir::{ObjectFilter as Filter, PlayerRef, PlayerSet};
        let own = |filter: &Filter| {
            matches!(
                filter,
                Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
            )
        };
        if filters.len() == 3
            && filters.iter().any(own)
            && filters
                .iter()
                .any(|f| matches!(f, Filter::CardType(CardType::Land)))
            && filters
                .iter()
                .any(|f| matches!(f, Filter::Supertype(SuperType::Snow)))
        {
            return Some(Self::SnowLandYouControl);
        }
        let [first, second] = filters else {
            return None;
        };
        if let Filter::Subtype(kind) = first
            && own(second)
        {
            return Some(Self::SubtypeYouControl(
                target_move::permanent_subtype_label(kind)?,
            ));
        }
        if let Filter::Subtype(kind) = second
            && own(first)
        {
            return Some(Self::SubtypeYouControl(
                target_move::permanent_subtype_label(kind)?,
            ));
        }
        let (kind, qualifier) = match (first, second) {
            (Filter::CardType(CardType::Artifact), Filter::CardType(CardType::Creature))
            | (Filter::CardType(CardType::Creature), Filter::CardType(CardType::Artifact)) => {
                return Some(Self::ArtifactCreature);
            }
            (Filter::CardType(kind), qualifier) | (qualifier, Filter::CardType(kind)) => {
                (kind, qualifier)
            }
            _ => return None,
        };
        let kind = target_move::permanent_type(kind)?;
        match qualifier {
            Filter::ControlledBy(PlayerSet::OpponentsOf(PlayerRef::AbilityController)) => {
                Some(Self::ByOpponent(kind))
            }
            Filter::Property {
                property,
                test:
                    ir::NumberTest::Compare {
                        comparison: ir::Comparison::LessOrEqual,
                        value: ir::Expr::Constant(cap),
                    },
            } if *cap >= 0 => match property {
                ir::Property::Power if kind == PermanentType::Creature => {
                    Some(Self::CreaturePower(*cap))
                }
                ir::Property::ManaValue => Some(Self::ManaValue(kind, *cap)),
                _ => None,
            },
            Filter::Not(excluded)
                if kind == PermanentType::Land
                    && matches!(excluded.as_ref(), Filter::Supertype(SuperType::Basic)) =>
            {
                Some(Self::NonbasicLand)
            }
            _ if kind == PermanentType::Creature => Self::creature_qualifier(qualifier),
            _ => None,
        }
    }

    fn creature_qualifier(filter: &ir::ObjectFilter) -> Option<Self> {
        use ir::ObjectFilter as Filter;
        match filter {
            Filter::Color(value) => Some(Self::CreatureColor(color(value)?, false)),
            Filter::AnyOf(alternatives) => {
                let [Filter::Color(first), Filter::Color(second)] = alternatives.as_slice() else {
                    return None;
                };
                let (first, second) = (color(first)?, color(second)?);
                (first != second).then_some(Self::CreatureColors(first, second))
            }
            Filter::Supertype(SuperType::Legendary) => Some(Self::LegendaryCreature),
            Filter::Not(excluded) => match excluded.as_ref() {
                Filter::HasKeyword(ir::Keyword::Flying) => Some(Self::CreatureWithoutFlying),
                Filter::Subtype(SubType::Wall) => Some(Self::CreatureWithoutSubtype("Wall")),
                Filter::State(ir::ObjectState::Commander) => Some(Self::NonCommanderCreature),
                Filter::Color(value) => Some(Self::CreatureColor(color(value)?, true)),
                _ => None,
            },
            Filter::HasAttached(attachment) => {
                let Filter::AllOf(filters) = attachment.as_ref() else {
                    return None;
                };
                let ([Filter::Subtype(SubType::Aura), Filter::Not(excluded)]
                | [Filter::Not(excluded), Filter::Subtype(SubType::Aura)]) = filters.as_slice()
                else {
                    return None;
                };
                matches!(excluded.as_ref(), Filter::SameObject(ir::ObjectRef::Source))
                    .then_some(Self::CreatureWithAnotherAura)
            }
            _ => None,
        }
    }

    pub(in super::super) fn attachment(self) -> (TargetSpecPredicate, &'static str) {
        use PermanentType::{Artifact, Creature, Land};
        use TargetSpecControllerRelation::{Any, OpponentOfSourceController, SourceController};
        use TargetSpecPredicate as Predicate;

        match self {
            Self::Opponent => (Predicate::OpponentPlayer, "keyword.enchant_opponent"),
            Self::Subtype(label) => (
                Predicate::PermanentSubtype(label.to_owned()),
                "keyword.enchant_subtype",
            ),
            Self::AnyTypes(first, second, third) => (
                Predicate::PermanentTypes(
                    [Some(first), Some(second), third]
                        .into_iter()
                        .flatten()
                        .collect(),
                ),
                "keyword.enchant_permanent_set",
            ),
            Self::TypeOrSubtype(kind, label) => (
                Predicate::PermanentTypesOrSubtypes {
                    card_types: vec![kind],
                    subtypes: vec![label.to_owned()],
                },
                "keyword.enchant_permanent_set",
            ),
            Self::CreaturePower(cap) => (
                Predicate::CreaturePowerAtMost(cap),
                "keyword.enchant_creature_power_at_most",
            ),
            Self::ManaValue(kind, cap) => (
                Predicate::ObjectNumericComparison(TargetSpecNumericComparison {
                    role: TargetSpecObjectRole::Permanent,
                    required_types: vec![kind],
                    value: TargetSpecNumericValue::ManaValue,
                    comparison: TargetSpecComparison::LessThanOrEqual,
                    operand: NumberExpr::Constant(cap),
                }),
                "keyword.enchant_permanent_mana_value",
            ),
            Self::CreatureWithAnotherAura => (
                Predicate::CreatureWithAttachedAura,
                "keyword.enchant_creature_with_another_aura_attached",
            ),
            Self::NonCommanderCreature => (
                Predicate::NonCommanderCreature,
                "keyword.enchant_noncommander_creature",
            ),
            Self::CreatureColors(first, second) => (
                Predicate::PermanentTypeColors {
                    card_types: vec![Creature],
                    colors: vec![first, second],
                },
                "keyword.enchant_color_creature_or",
            ),
            other => {
                let mut predicate =
                    crate::compiler_clause_parts::creature_characteristics(Vec::new(), Any);
                let Predicate::PermanentCharacteristics {
                    required_types,
                    required_subtypes,
                    required_supertypes,
                    required_colors,
                    excluded_types,
                    excluded_subtypes,
                    excluded_supertypes,
                    excluded_colors,
                    excluded_keywords,
                    controller,
                    ..
                } = &mut predicate
                else {
                    unreachable!("creature characteristics construct a characteristics predicate")
                };
                let syntax = match other {
                    Self::Nonland => {
                        required_types.clear();
                        excluded_types.push(Land);
                        "keyword.enchant_permanent_set"
                    }
                    Self::NonbasicLand => {
                        *required_types = vec![Land];
                        excluded_supertypes.push("Basic".to_owned());
                        "keyword.enchant_permanent_set"
                    }
                    Self::SnowLandYouControl => {
                        *required_types = vec![Land];
                        required_supertypes.push("Snow".to_owned());
                        *controller = SourceController;
                        "keyword.enchant_permanent_characteristics"
                    }
                    Self::SubtypeYouControl(label) => {
                        required_types.clear();
                        required_subtypes.push(label.to_owned());
                        *controller = SourceController;
                        "keyword.enchant_subtype_you_control"
                    }
                    Self::ByOpponent(kind) => {
                        *required_types = vec![kind];
                        *controller = OpponentOfSourceController;
                        "keyword.enchant_opponent_permanent_type"
                    }
                    Self::ArtifactCreature => {
                        *required_types = vec![Artifact, Creature];
                        "keyword.enchant_permanent_characteristics"
                    }
                    Self::CreatureWithoutFlying => {
                        excluded_keywords.push(GrantedKeyword::Flying);
                        "keyword.enchant_creature_without_flying"
                    }
                    Self::CreatureWithoutSubtype(label) => {
                        excluded_subtypes.push(label.to_owned());
                        "keyword.enchant_non_wall_creature"
                    }
                    Self::LegendaryCreature => {
                        required_supertypes.push("Legendary".to_owned());
                        "keyword.enchant_permanent_characteristics"
                    }
                    Self::CreatureColor(color, excluded) => {
                        if excluded {
                            excluded_colors.push(color);
                        } else {
                            required_colors.push(color);
                        }
                        "keyword.enchant_permanent_characteristics"
                    }
                    _ => unreachable!("other host predicates are lowered directly"),
                };
                (predicate, syntax)
            }
        }
    }

    pub(in super::super) fn creature(self) -> bool {
        matches!(
            self,
            Self::ArtifactCreature
                | Self::ByOpponent(PermanentType::Creature)
                | Self::CreaturePower(_)
                | Self::ManaValue(PermanentType::Creature, _)
                | Self::CreatureWithAnotherAura
                | Self::CreatureWithoutFlying
                | Self::NonCommanderCreature
                | Self::CreatureWithoutSubtype(_)
                | Self::LegendaryCreature
                | Self::CreatureColor(..)
                | Self::CreatureColors(..)
        )
    }

    pub(in super::super) fn control_selector(self) -> Option<StaticPermanentSelector> {
        use PermanentType::{Artifact, Creature, Land};
        let mut selector = crate::compiler_static::attached_selector(Creature);
        match self {
            Self::ArtifactCreature => selector.permanent_types = vec![Artifact, Creature],
            Self::ByOpponent(kind) | Self::ManaValue(kind, _) => {
                selector.permanent_types = vec![kind];
            }
            Self::NonbasicLand | Self::SnowLandYouControl => selector.permanent_types = vec![Land],
            Self::Subtype("Equipment") | Self::SubtypeYouControl("Equipment") => {
                selector.permanent_types = vec![Artifact];
                selector.subtypes.push("Equipment".to_owned());
            }
            Self::Subtype(label) | Self::SubtypeYouControl(label) => {
                selector.permanent_types.clear();
                selector.subtypes.push(label.to_owned());
            }
            Self::AnyTypes(..) | Self::TypeOrSubtype(..) | Self::Nonland => {
                selector.permanent_types.clear();
            }
            host if host.creature() => {}
            _ => return None,
        }
        Some(selector)
    }
}
