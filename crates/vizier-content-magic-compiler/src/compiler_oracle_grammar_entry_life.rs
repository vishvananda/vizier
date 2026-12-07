//! As-enters life payment and the characteristic definition reading its receipt.

use oracle_ir_grammar::model::ir::{
    Ability, Change, CostPart, EffectSubjects, EventZone, Expr, ManaColor, ObjectFilter,
    ObjectKind, ObjectRef, ObjectSet, Operation, PlayerRef, PlayerSet, ReplacementActive,
    ReplacementEvent, StaticKind, ZoneScope,
};

use super::{Lowered, single_operation, without_presentation};

pub(in crate::compiler) fn has_pair(abilities: &[Ability]) -> bool {
    let mut payments = 0;
    let mut definitions = 0;
    for ability in abilities.iter().map(without_presentation) {
        payments += usize::from(is_payment(ability));
        definitions += usize::from(is_characteristic_definition(ability));
    }
    payments == 1 && definitions == 1
}

pub(in crate::compiler) fn lower(ability: &Ability) -> Option<Lowered> {
    let ability = without_presentation(ability);
    if is_payment(ability) {
        Some(crate::compiler_stored_integer::entry_life_payment())
    } else {
        is_characteristic_definition(ability)
            .then(crate::compiler_stored_integer::entry_life_characteristics)
    }
}

fn is_payment(ability: &Ability) -> bool {
    let Ability::Replacement {
        active: ReplacementActive::SourceEntering,
        event:
            ReplacementEvent::Enter {
                objects: ObjectFilter::SameObject(ObjectRef::Source),
            },
        body,
    } = ability
    else {
        return false;
    };
    let Some(Operation::PayRepeatedly {
        player: PlayerRef::AbilityController,
        cost,
        at_most: Expr::Add(left, right),
    }) = single_operation(body)
    else {
        return false;
    };
    if !matches!(cost.parts.as_slice(), [CostPart::Life(Expr::Constant(1))]) {
        return false;
    }
    let (Expr::CountObjects(left), Expr::CountObjects(right)) = (left.as_ref(), right.as_ref())
    else {
        return false;
    };
    (white_opponents_permanents(left) && white_opponents_grave_cards(right))
        || (white_opponents_permanents(right) && white_opponents_grave_cards(left))
}

fn white_opponents_permanents(objects: &ObjectSet) -> bool {
    let ObjectSet::Zone {
        scope: ZoneScope::Shared(EventZone::Battlefield),
        kind: ObjectKind::Permanent,
        filter: ObjectFilter::AllOf(filters),
    } = objects
    else {
        return false;
    };
    filters.len() == 3
        && filters.iter().any(|filter| matches!(filter, ObjectFilter::Color(ManaColor::White)))
        && filters.iter().any(|filter| {
            matches!(filter, ObjectFilter::ControlledBy(PlayerSet::OpponentsOf(PlayerRef::AbilityController)))
        })
        && filters.iter().any(|filter| {
            matches!(filter, ObjectFilter::Not(excluded) if matches!(excluded.as_ref(), ObjectFilter::Token))
        })
}

fn white_opponents_grave_cards(objects: &ObjectSet) -> bool {
    matches!(
        objects,
        ObjectSet::Zone {
            scope: ZoneScope::Players {
                zone: EventZone::Graveyard,
                players: PlayerSet::OpponentsOf(PlayerRef::AbilityController),
            },
            kind: ObjectKind::Card,
            filter: ObjectFilter::Color(ManaColor::White),
        }
    )
}

fn is_characteristic_definition(ability: &Ability) -> bool {
    let Ability::Static {
        kind:
            StaticKind::CharacteristicDefining {
                keyword: None,
                contributes_to_color_identity: false,
            },
        affected: EffectSubjects::Objects(ObjectSet::One(ObjectRef::Source)),
        changes,
    } = ability
    else {
        return false;
    };
    matches!(
        changes.as_slice(),
        [Change::SetBasePowerToughness {
            power: Some(Expr::EntryLifePaid(ObjectRef::Source)),
            toughness: Some(Expr::EntryLifePaid(ObjectRef::Source)),
        }]
    )
}
