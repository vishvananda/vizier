//! Source characteristic definitions computed from typed object counts.

use oracle_ir_grammar::model::{
    ir::{
        self, Change, EventZone, Expr, ObjectFilter, ObjectKind, ObjectSet, PlayerRef, PlayerSet,
        ZoneScope,
    },
    mtg_types::{CardType, SubType, SuperType},
};
use vizier_content_magic::CharacteristicExpression;

use crate::{CharacteristicCount, EntryValueKind, characteristic_count};

use super::{Lowered, Source};

pub(super) fn lower(changes: &[Change], source: Source<'_>) -> Option<Lowered> {
    let expr = |value| expression(value, source);
    let (ast, syntax, mechanic) = match changes {
        [Change::SetBasePowerToughness { power, toughness }] => match (power, toughness) {
            (Some(power), Some(toughness)) => {
                characteristic_count::definition_ast(expr(power)?, Some(expr(toughness)?))
            }
            (Some(power), None) => characteristic_count::definition_ast(expr(power)?, None),
            (None, Some(toughness)) => {
                characteristic_count::toughness_definition_ast(expr(toughness)?)
            }
            (None, None) => return None,
        },
        [
            Change::Colors {
                mode: ir::ChangeMode::Set,
                colors,
            },
        ] if colors.len() == 5
            && [
                ir::ManaColor::White,
                ir::ManaColor::Blue,
                ir::ManaColor::Black,
                ir::ManaColor::Red,
                ir::ManaColor::Green,
            ]
            .iter()
            .all(|color| colors.contains(color)) =>
        {
            return Some(crate::compiler_static_color_effects::source_all_colors());
        }
        _ => return None,
    };
    if matches!(
        changes,
        [Change::SetBasePowerToughness {
            power: Some(Expr::CountManaSymbols { .. }),
            toughness: Some(Expr::CountManaSymbols { .. })
        }]
    ) {
        let labelled = source
            .clause
            .is_some_and(|text| text.starts_with("Chroma — "));
        return Some((
            ast,
            "static.chroma_characteristics",
            if labelled {
                "chroma.characteristics"
            } else {
                "mana_symbols.characteristics"
            },
        ));
    }
    let syntax = match source
        .clause
        .and_then(|clause| characteristic_count::subject_name(source.name, clause))
    {
        Some(name) if name != source.name => "static.power_toughness_equal_to_count_short_named",
        _ => syntax,
    };
    Some((ast, syntax, mechanic))
}

pub(super) fn expression(expr: &Expr, source: Source<'_>) -> Option<CharacteristicExpression> {
    use CharacteristicExpression::{Add, Constant};
    let Expr::Add(left, right) = expr else {
        return count(expr, source);
    };
    let (left, right) = match (left.as_ref(), right.as_ref()) {
        (Expr::Constant(value), expr) => (Constant(*value), count(expr, source)?),
        (expr, Expr::Constant(value)) => (count(expr, source)?, Constant(*value)),
        _ => return None,
    };
    Some(Add(Box::new(left), Box::new(right)))
}

fn count(expr: &Expr, source: Source<'_>) -> Option<CharacteristicExpression> {
    let selector = match expr {
        Expr::CountObjects(objects) => match objects.as_ref() {
            ObjectSet::Zone {
                scope: ZoneScope::Shared(EventZone::Battlefield),
                kind: ObjectKind::Permanent,
                filter: ObjectFilter::AllOf(filters),
            } => return battlefield(filters, source.entry_choices, source.name),
            ObjectSet::Zone {
                scope:
                    ZoneScope::Players {
                        zone: EventZone::Graveyard,
                        players,
                    },
                kind: ObjectKind::Card,
                filter,
            } => graveyard(players, filter)?,
            _ => return None,
        },
        Expr::CountDistinct {
            objects,
            property: ir::DistinctProperty::CardTypes,
        } if matches!(
            objects.as_ref(),
            ObjectSet::Zone {
                scope: ZoneScope::Players {
                    zone: EventZone::Graveyard,
                    players: PlayerSet::All
                },
                kind: ObjectKind::Card,
                filter: ObjectFilter::Any,
            }
        ) =>
        {
            CharacteristicCount::AllGraveyardCardTypes
        }
        Expr::CountManaSymbols { objects, colors } => {
            let [color] = colors.as_slice() else {
                return None;
            };
            let color =
                super::color(color).filter(|color| *color != crate::ManaColor::Colorless)?;
            match objects.as_ref() {
                ObjectSet::Zone {
                    scope:
                        ZoneScope::Players {
                            zone: EventZone::Graveyard,
                            players: PlayerSet::One(PlayerRef::AbilityController),
                        },
                    kind: ObjectKind::Card,
                    filter: ObjectFilter::Any,
                } => CharacteristicCount::ControllerGraveyardManaSymbols(color),
                objects if controlled_permanents(objects) => {
                    CharacteristicCount::ControllerPermanentManaSymbols(color)
                }
                _ => return None,
            }
        }
        _ if controlled_color_count(expr) => CharacteristicCount::SourceControllerColors,
        _ => return None,
    };
    Some(CharacteristicExpression::Count(selector))
}

pub(super) fn controlled_color_count(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::CountDistinct { objects, property: ir::DistinctProperty::Colors }
            if controlled_permanents(objects)
    )
}

pub(super) fn controlled_permanents(objects: &ObjectSet) -> bool {
    matches!(
        objects,
        ObjectSet::Zone {
            scope: ZoneScope::Shared(EventZone::Battlefield),
            kind: ObjectKind::Permanent,
            filter: ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
        }
    )
}

fn graveyard(players: &PlayerSet, filter: &ObjectFilter) -> Option<CharacteristicCount> {
    Some(match (players, filter) {
        (PlayerSet::All, ObjectFilter::Any) => CharacteristicCount::AllGraveyardCards,
        (PlayerSet::All, ObjectFilter::CardType(CardType::Creature)) => {
            CharacteristicCount::AllGraveyardCreatureCards
        }
        (PlayerSet::All, ObjectFilter::CardType(CardType::Artifact)) => {
            CharacteristicCount::AllGraveyardArtifactCards
        }
        (PlayerSet::One(PlayerRef::AbilityController), ObjectFilter::Any) => {
            CharacteristicCount::SourceControllerGraveyardCards
        }
        _ => return None,
    })
}

fn battlefield(
    filters: &[ObjectFilter],
    choices: &[EntryValueKind],
    source_name: &str,
) -> Option<CharacteristicExpression> {
    use ObjectFilter::{CardType as Type, ControlledBy, Not, Subtype, Supertype};
    let mut parts = filters.iter();
    let controller = parts.find_map(|filter| match filter {
        ControlledBy(players) => Some(players),
        _ => None,
    });
    let has = |test: fn(&ObjectFilter) -> bool| filters.iter().any(test);
    let excludes_source = |filter: &ObjectFilter| matches!(filter, Not(inner) if matches!(inner.as_ref(), ObjectFilter::SameObject(ir::ObjectRef::Source)));
    if filters.len() == 2 && has(excludes_source) {
        let subtype = filters.iter().find_map(|filter| match filter {
            Subtype(subtype) => super::tokens::creature_subtype(subtype),
            _ => None,
        })?;
        return Some(CharacteristicExpression::OtherBattlefieldSubtype(
            subtype.to_owned(),
        ));
    }
    let single_filter = || {
        filters
            .iter()
            .find(|filter| !matches!(filter, ControlledBy(_)))
    };
    let selector = match (filters.len(), controller) {
        (2, None)
            if has(|filter| matches!(filter, Type(CardType::Creature)))
                && filters.iter().any(
                    |filter| matches!(filter, ObjectFilter::Name(name) if name == source_name),
                ) =>
        {
            CharacteristicCount::BattlefieldCreaturesNamedSource
        }
        (2, Some(PlayerSet::One(PlayerRef::AbilityController))) => match single_filter()? {
            Type(CardType::Creature) => CharacteristicCount::SourceControllerCreatures,
            Type(CardType::Artifact) => CharacteristicCount::SourceControllerArtifacts,
            Type(CardType::Enchantment) => CharacteristicCount::SourceControllerEnchantments,
            Type(CardType::Land) => CharacteristicCount::SourceControllerLands,
            Subtype(SubType::Swamp) => CharacteristicCount::SourceControllerSwamps,
            Subtype(SubType::Forest) => CharacteristicCount::SourceControllerForests,
            _ => return None,
        },
        (2, Some(PlayerSet::One(PlayerRef::Chosen))) if choices == [EntryValueKind::Opponent] => {
            match single_filter()? {
                Type(CardType::Creature) => CharacteristicCount::ChosenPlayerCreatures,
                _ => return None,
            }
        }
        (2, Some(PlayerSet::OpponentsOf(PlayerRef::AbilityController))) => match single_filter()? {
            Type(CardType::Artifact) => CharacteristicCount::OpponentsArtifacts,
            Subtype(SubType::Swamp) => CharacteristicCount::OpponentsSwamps,
            _ => return None,
        },
        (3, Some(PlayerSet::One(PlayerRef::AbilityController))) => {
            if has(|filter| matches!(filter, Type(CardType::Land)))
                && has(|filter| matches!(filter, Supertype(SuperType::Snow)))
            {
                CharacteristicCount::SourceControllerSnowLands
            } else if has(|filter| matches!(filter, Type(CardType::Creature)))
                && has(
                    |filter| matches!(filter, Not(inner) if matches!(inner.as_ref(), Subtype(SubType::Wall))),
                )
            {
                CharacteristicCount::SourceControllerNonWallCreatures
            } else {
                return None;
            }
        }
        _ => return None,
    };
    Some(CharacteristicExpression::Count(selector))
}
