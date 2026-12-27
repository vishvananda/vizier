//! Characteristic-defining colors, power and toughness apply in every zone (604.3).
use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType, SuperType},
};
use vizier_content_magic::CharacteristicExpression;

use super::static_ability::NodeStatic;
use crate::CharacteristicCount;

pub(super) fn power_toughness(
    kind: &ir::StaticKind,
    affected: &ir::EffectSubjects,
    changes: &[ir::Change],
) -> Option<(CharacteristicExpression, CharacteristicExpression)> {
    if !defining_source(kind, affected) {
        return None;
    }
    let [
        ir::Change::SetBasePowerToughness {
            power: Some(power),
            toughness: Some(toughness),
        },
    ] = changes
    else {
        return None;
    };
    Some((expression(power)?, expression(toughness)?))
}

pub(super) fn lower(
    lowering: &mut super::context::Lowering,
    kind: &ir::StaticKind,
    affected: &ir::EffectSubjects,
    changes: &[ir::Change],
) -> Option<NodeStatic> {
    if lowering.guards.turn_characteristics
        && matches!(kind, ir::StaticKind::Ordinary)
        && matches!(
            affected,
            ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        )
        && let [
            ir::Change::SetBasePowerToughness {
                power: Some(power),
                toughness: Some(toughness),
            },
        ] = changes
    {
        let power = expression(power)?;
        let toughness = expression(toughness)?;
        let mut node = super::static_ability::source_contribution(
            crate::characteristic_count::program(Some(&power), Some(&toughness)),
            Vec::new(),
            false,
        );
        node.zones = Some(vec![crate::AbilityZone::Any]);
        return Some(node);
    }
    if !defining_source(kind, affected) {
        return None;
    }
    if let [
        ir::Change::Colors {
            mode: ir::ChangeMode::Set,
            colors,
        },
    ] = changes
    {
        if !matches!(
            kind,
            ir::StaticKind::CharacteristicDefining {
                contributes_to_color_identity: true,
                ..
            }
        ) {
            return None;
        }
        let mut node = super::static_ability::color_set(super::static_ability::color_mask(colors)?);
        node.zones = Some(vec![crate::AbilityZone::Any]);
        return Some(node);
    }
    let [ir::Change::SetBasePowerToughness { power, toughness }] = changes else {
        return None;
    };
    // A granted ability's source is its recipient, not the printed face.
    let source_name = (lowering.origin == super::context::AbilityOrigin::Printed)
        .then_some(
            lowering
                .printed_face
                .as_ref()
                .map(|face| face.name.as_str()),
        )
        .flatten();
    let entry = lowering.single_entry_value();
    let printed = lowering.origin == super::context::AbilityOrigin::Printed;
    let forests = lowering
        .printed_face
        .as_ref()
        .is_some_and(|face| face.entry.forests);
    let bound = |expr: &ir::Expr| {
        sacrificed_forests(expr, forests && printed)
            .or_else(|| bound_expression(expr, entry, source_name, printed))
    };
    let power = match power {
        Some(expr) => Some(bound(expr)?),
        None => None,
    };
    let toughness = match toughness {
        Some(expr) => Some(bound(expr)?),
        None => None,
    };
    if power.is_none() && toughness.is_none() {
        return None;
    }
    if power.as_ref().is_some_and(uses_stored_integer)
        || toughness.as_ref().is_some_and(uses_stored_integer)
    {
        lowering.stored_number.reader = true;
    }
    if power.as_ref().is_some_and(uses_crafted_materials)
        || toughness.as_ref().is_some_and(uses_crafted_materials)
    {
        lowering.crafted_materials = Some(super::context::CraftInput::Characteristics);
    }
    Some(NodeStatic {
        contribution: None,
        effects: Vec::new(),
        program: crate::characteristic_count::program(power.as_ref(), toughness.as_ref()),
        zones: Some(vec![crate::AbilityZone::Any]),
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    })
}

fn defining_source(kind: &ir::StaticKind, affected: &ir::EffectSubjects) -> bool {
    matches!(
        kind,
        ir::StaticKind::CharacteristicDefining { keyword: None, .. }
    ) && matches!(
        affected,
        ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
    )
}

pub(super) fn expression(expr: &ir::Expr) -> Option<CharacteristicExpression> {
    bound_expression(expr, None, None, false)
}

fn mana_symbols(expr: &ir::Expr) -> Option<CharacteristicExpression> {
    if let ir::Expr::CountManaSymbols { objects, colors } = expr {
        let [color] = colors.as_slice() else {
            return None;
        };
        let color = super::vocabulary::fixed_color(color)
            .filter(|color| *color != crate::ManaColor::Colorless)?;
        let count = if controlled_permanents(objects) {
            CharacteristicCount::ControllerPermanentManaSymbols(color)
        } else if matches!(
            objects.as_ref(),
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Players {
                    zone: ir::EventZone::Graveyard,
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                },
                kind: ir::ObjectKind::Card,
                filter: ir::ObjectFilter::Any,
            }
        ) {
            CharacteristicCount::ControllerGraveyardManaSymbols(color)
        } else {
            return None;
        };
        return Some(CharacteristicExpression::Count(count));
    }
    None
}

fn property_count(expr: &ir::Expr, allow_craft: bool) -> Option<CharacteristicExpression> {
    use CharacteristicExpression::Count;
    if let ir::Expr::CountDistinct {
        objects,
        property: ir::DistinctProperty::BasicLandTypes,
    } = expr
        && let ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: ir::ObjectFilter::AllOf(filters),
        } = objects.as_ref()
        && filters.len() == 2
        && filters
            .iter()
            .any(|filter| matches!(filter, ir::ObjectFilter::CardType(CardType::Land)))
        && filters.iter().any(|filter| {
            matches!(
                filter,
                ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                    ir::PlayerRef::AbilityController
                ))
            )
        })
    {
        return Some(Count(CharacteristicCount::SourceControllerBasicLandTypes));
    }
    if let ir::Expr::CountDistinct {
        objects,
        property: ir::DistinctProperty::CardTypes,
    } = expr
        && matches!(
            objects.as_ref(),
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Players {
                    zone: ir::EventZone::Graveyard,
                    players: ir::PlayerSet::All
                },
                kind: ir::ObjectKind::Card,
                filter: ir::ObjectFilter::Any,
            }
        )
    {
        return Some(Count(CharacteristicCount::AllGraveyardCardTypes));
    }
    if matches!(expr, ir::Expr::CountManaSymbols { .. }) {
        return mana_symbols(expr);
    }
    if let ir::Expr::CountDistinct {
        objects,
        property: ir::DistinctProperty::Colors,
    } = expr
        && allow_craft
        && super::objects::cards_exiled_with_source(objects)
    {
        return Some(Count(CharacteristicCount::CraftedMaterialColors));
    }
    if let ir::Expr::CountDistinct {
        objects,
        property: ir::DistinctProperty::Colors,
    } = expr
        && controlled_permanents(objects)
    {
        return Some(Count(CharacteristicCount::SourceControllerColors));
    }
    None
}

/// "The number of Forests sacrificed as it entered": each permanent that the
/// face sacrifices is a Forest, so this is the number that the entry records.
fn sacrificed_forests(expr: &ir::Expr, face_sacrifices: bool) -> Option<CharacteristicExpression> {
    let ir::Expr::CountObjects(set) = expr else {
        return None;
    };
    let ir::ObjectSet::Matching {
        objects,
        filter: ir::ObjectFilter::Subtype(oracle_ir_grammar::model::mtg_types::SubType::Forest),
    } = set.as_ref()
    else {
        return None;
    };
    (face_sacrifices
        && matches!(
            objects.as_ref(),
            ir::ObjectSet::SacrificedAsEntered(ir::ObjectRef::Source)
        ))
    .then_some(CharacteristicExpression::StoredInteger {
        slot: vizier_content_magic::devour_count::SLOT,
        default: 0,
    })
}

fn uses_stored_integer(expr: &CharacteristicExpression) -> bool {
    match expr {
        CharacteristicExpression::StoredInteger { slot, .. } => {
            *slot != vizier_content_magic::devour_count::SLOT
        }
        CharacteristicExpression::Add(left, right)
        | CharacteristicExpression::Subtract(left, right) => {
            uses_stored_integer(left) || uses_stored_integer(right)
        }
        CharacteristicExpression::Constant(_)
        | CharacteristicExpression::Count(_)
        | CharacteristicExpression::OtherBattlefieldSubtype(_)
        | CharacteristicExpression::EntryLifePaid => false,
    }
}

fn uses_crafted_materials(expr: &CharacteristicExpression) -> bool {
    match expr {
        CharacteristicExpression::Count(CharacteristicCount::CraftedMaterialColors) => true,
        CharacteristicExpression::Add(left, right)
        | CharacteristicExpression::Subtract(left, right) => {
            uses_crafted_materials(left) || uses_crafted_materials(right)
        }
        CharacteristicExpression::Constant(_)
        | CharacteristicExpression::Count(_)
        | CharacteristicExpression::OtherBattlefieldSubtype(_)
        | CharacteristicExpression::StoredInteger { .. }
        | CharacteristicExpression::EntryLifePaid => false,
    }
}

/// "Your" and, in a quoted ability of a token, "its controller's" (rule
/// 109.5).
fn source_controller(players: &ir::PlayerSet) -> bool {
    matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    ) || matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::ControllerOf(object))
            if matches!(object.as_ref(), ir::ObjectRef::Source)
    )
}

fn bound_expression(
    expr: &ir::Expr,
    entry: Option<crate::EntryValueKind>,
    source_name: Option<&str>,
    allow_craft: bool,
) -> Option<CharacteristicExpression> {
    use CharacteristicExpression::{Add, Constant, Count, Subtract};
    if allow_craft && matches!(expr, ir::Expr::ChosenNumber) {
        return Some(CharacteristicExpression::StoredInteger {
            slot: 0,
            default: 0,
        });
    }
    if matches!(expr, ir::Expr::EntryLifePaid(ir::ObjectRef::Source)) {
        return Some(CharacteristicExpression::EntryLifePaid);
    }
    if let ir::Expr::Constant(value) = expr {
        return Some(Constant(*value));
    }
    if let ir::Expr::Add(left, right) = expr {
        return Some(Add(
            Box::new(bound_expression(left, entry, source_name, allow_craft)?),
            Box::new(bound_expression(right, entry, source_name, allow_craft)?),
        ));
    }
    if let ir::Expr::Subtract(left, right) = expr {
        return Some(Subtract(
            Box::new(bound_expression(left, entry, source_name, allow_craft)?),
            Box::new(bound_expression(right, entry, source_name, allow_craft)?),
        ));
    }
    if matches!(
        expr,
        ir::Expr::CountDistinct { .. } | ir::Expr::CountManaSymbols { .. }
    ) {
        return property_count(expr, allow_craft);
    }
    let ir::Expr::CountObjects(objects) = expr else {
        return None;
    };
    if matches!(
        objects.as_ref(),
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                zone: ir::EventZone::Hand,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController)
            },
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::Any,
        }
    ) {
        return Some(Count(CharacteristicCount::SourceControllerHandSize));
    }
    if let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                players,
            },
        kind: ir::ObjectKind::Card,
        filter,
    } = objects.as_ref()
    {
        if matches!(players, ir::PlayerSet::All) {
            if matches!(filter, ir::ObjectFilter::Any) {
                return Some(Count(CharacteristicCount::AllGraveyardCards));
            }
            if matches!(filter, ir::ObjectFilter::CardType(CardType::Creature)) {
                return Some(Count(CharacteristicCount::AllGraveyardCreatureCards));
            }
            if matches!(filter, ir::ObjectFilter::CardType(CardType::Artifact)) {
                return Some(Count(CharacteristicCount::AllGraveyardArtifactCards));
            }
        }
        if source_controller(players) {
            if matches!(filter, ir::ObjectFilter::Any) {
                return Some(Count(CharacteristicCount::SourceControllerGraveyardCards));
            }
            if matches!(filter, ir::ObjectFilter::CardType(CardType::Creature)) {
                return Some(Count(
                    CharacteristicCount::SourceControllerGraveyardCreatureCards,
                ));
            }
            if let ir::ObjectFilter::AnyOf(types) = filter
                && matches!(
                    types.as_slice(),
                    [
                        ir::ObjectFilter::CardType(CardType::Instant),
                        ir::ObjectFilter::CardType(CardType::Sorcery)
                    ] | [
                        ir::ObjectFilter::CardType(CardType::Sorcery),
                        ir::ObjectFilter::CardType(CardType::Instant)
                    ]
                )
            {
                return Some(Count(
                    CharacteristicCount::SourceControllerGraveyardInstantOrSorceryCards,
                ));
            }
        }
        return None;
    }
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(filters),
    } = objects.as_ref()
    else {
        return None;
    };
    // Each accepted selector consumes every predicate, including exclusions.
    if filters.len() == 2
        && filters.iter().any(|filter| matches!(filter, ir::ObjectFilter::CardType(CardType::Creature)))
        && filters.iter().any(|filter| matches!(filter, ir::ObjectFilter::Name(name) if Some(name.as_str()) == source_name))
    {
        return Some(Count(CharacteristicCount::BattlefieldCreaturesNamedSource));
    }
    if filters.len() == 2 {
        let subtype = filters.iter().find_map(|filter| {
            if let ir::ObjectFilter::Subtype(subtype) = filter {
                super::vocabulary::creature_type_name(subtype)
            } else {
                None
            }
        });
        if let Some(subtype) = subtype
            && filters.iter().any(|filter| {
                matches!(filter, ir::ObjectFilter::Not(inner)
                if matches!(inner.as_ref(), ir::ObjectFilter::SameObject(ir::ObjectRef::Source)))
            })
        {
            return Some(CharacteristicExpression::OtherBattlefieldSubtype(
                subtype.to_owned(),
            ));
        }
        let other = filters
            .iter()
            .find(|filter| !matches!(filter, ir::ObjectFilter::ControlledBy(_)));
        if filters.iter().any(|filter| {
            matches!(
                filter,
                ir::ObjectFilter::ControlledBy(ir::PlayerSet::OpponentsOf(
                    ir::PlayerRef::AbilityController
                ))
            )
        }) {
            if matches!(other, Some(ir::ObjectFilter::CardType(CardType::Artifact))) {
                return Some(Count(CharacteristicCount::OpponentsArtifacts));
            }
            if matches!(other, Some(ir::ObjectFilter::Subtype(SubType::Swamp))) {
                return Some(Count(CharacteristicCount::OpponentsSwamps));
            }
        }
        if entry == Some(crate::EntryValueKind::Opponent)
            && filters.iter().any(|filter| {
                matches!(
                    filter,
                    ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::Chosen))
                )
            })
            && matches!(other, Some(ir::ObjectFilter::CardType(CardType::Creature)))
        {
            return Some(Count(CharacteristicCount::ChosenPlayerCreatures));
        }
    }
    if filters.len() == 3
        && filters.iter().any(|filter| {
            matches!(
                filter,
                ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                    ir::PlayerRef::AbilityController
                ))
            )
        })
    {
        if filters
            .iter()
            .any(|filter| matches!(filter, ir::ObjectFilter::CardType(CardType::Land)))
            && filters
                .iter()
                .any(|filter| matches!(filter, ir::ObjectFilter::Supertype(SuperType::Snow)))
        {
            return Some(Count(CharacteristicCount::SourceControllerSnowLands));
        }
        if filters.iter().any(|filter| matches!(filter, ir::ObjectFilter::CardType(CardType::Creature)))
            && filters.iter().any(|filter| matches!(filter, ir::ObjectFilter::Not(inner) if matches!(inner.as_ref(), ir::ObjectFilter::Subtype(SubType::Wall))))
        {
            return Some(Count(CharacteristicCount::SourceControllerNonWallCreatures));
        }
    }
    let [a, b] = filters.as_slice() else {
        return None;
    };
    let controlled = |filter: &ir::ObjectFilter| {
        matches!(
            filter,
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
    };
    let kind = if controlled(a) {
        b
    } else if controlled(b) {
        a
    } else {
        return None;
    };
    if let ir::ObjectFilter::Subtype(SubType::Swamp) = kind {
        return Some(Count(CharacteristicCount::SourceControllerSwamps));
    }
    if let ir::ObjectFilter::Subtype(SubType::Forest) = kind {
        return Some(Count(CharacteristicCount::SourceControllerForests));
    }
    if let ir::ObjectFilter::CardType(CardType::Creature) = kind {
        return Some(Count(CharacteristicCount::SourceControllerCreatures));
    }
    if let ir::ObjectFilter::CardType(CardType::Land) = kind {
        return Some(Count(CharacteristicCount::SourceControllerLands));
    }
    if let ir::ObjectFilter::CardType(CardType::Artifact) = kind {
        return Some(Count(CharacteristicCount::SourceControllerArtifacts));
    }
    if let ir::ObjectFilter::CardType(CardType::Enchantment) = kind {
        return Some(Count(CharacteristicCount::SourceControllerEnchantments));
    }
    None
}

fn controlled_permanents(objects: &ir::ObjectSet) -> bool {
    matches!(
        objects,
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                ir::PlayerRef::AbilityController
            )),
        }
    )
}

#[cfg(test)]
mod named_count_tests {
    use super::*;

    #[test]
    fn named_creature_count_requires_bound_name_and_all_predicates() {
        let mut expr: ir::Expr = serde_json::from_value(serde_json::json!({
            "kind":"CountObjects", "args":{"kind":"Zone", "args":{
                "scope":{"Shared":"Battlefield"}, "kind":"Permanent",
                "filter":{"kind":"AllOf", "args":[
                    {"kind":"CardType","args":"Creature"},
                    {"kind":"Name","args":"Rat Probe"}
                ]}
            }}
        }))
        .unwrap();
        let expected = Some(CharacteristicExpression::Count(
            CharacteristicCount::BattlefieldCreaturesNamedSource,
        ));
        assert_eq!(
            bound_expression(&expr, None, Some("Rat Probe"), false),
            expected
        );
        assert_eq!(bound_expression(&expr, None, None, false), None);
        assert_eq!(bound_expression(&expr, None, Some("Other"), false), None);
        if let ir::Expr::CountObjects(objects) = &mut expr
            && let ir::ObjectSet::Zone {
                filter: ir::ObjectFilter::AllOf(filters),
                ..
            } = objects.as_mut()
        {
            filters.push(ir::ObjectFilter::Tapped);
        } else {
            panic!("expected battlefield count");
        }
        assert_eq!(
            bound_expression(&expr, None, Some("Rat Probe"), false),
            None
        );
    }
    #[test]
    fn crafted_color_count_requires_source_relative_exile_cards() {
        let mut expr: ir::Expr = serde_json::from_value(serde_json::json!({
            "kind":"CountDistinct", "args":{"property":"Colors", "objects":{
                "kind":"Zone", "args":{"scope":{"Shared":"Exile"}, "kind":"Card",
                    "filter":{"kind":"ExiledWith","args":{"kind":"Source"}}}
            }}
        }))
        .unwrap();
        assert_eq!(bound_expression(&expr, None, None, false), None);
        assert_eq!(
            bound_expression(&expr, None, None, true),
            Some(CharacteristicExpression::Count(
                CharacteristicCount::CraftedMaterialColors
            ))
        );
        if let ir::Expr::CountDistinct { objects, .. } = &mut expr
            && let ir::ObjectSet::Zone { filter, .. } = objects.as_mut()
        {
            *filter = ir::ObjectFilter::Any;
        } else {
            panic!("expected zone count");
        }
        assert_eq!(bound_expression(&expr, None, None, true), None);
    }
}
