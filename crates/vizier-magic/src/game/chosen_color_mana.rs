//! Read the current incarnation's choice, including permitted information snapshots.

use super::query::RulesQuery;
use crate::state::{CHOSEN_COLOR_DESIGNATION, ObjectReference, TypedValue};
use vizier_content_magic::ManaColor;

pub(super) const PAIR_RULE: crate::state::RuleTag = crate::state::RuleTag(70610);

/// Only a linked pair on this incarnation contributes. A source with no
/// choices (for example a later copy) counts zero, as required by rule 607.
pub(super) fn matching(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    colors: vizier_content_magic::ColorSet,
) -> Option<u32> {
    let source = query.reference_object(source)?;
    let mut mask = 0;
    for designation in source.designations.iter() {
        if designation.kind == CHOSEN_COLOR_DESIGNATION
            && designation.source == crate::state::RulesSource::Rule(PAIR_RULE)
        {
            let TypedValue::Color(color) = designation.value else {
                return None;
            };
            mask |= mana_color(color).runtime_bit();
        }
    }
    Some((mask & colors.bits()).count_ones())
}

fn mana_color(color: crate::state::Color) -> ManaColor {
    match color {
        crate::state::Color::White => ManaColor::White,
        crate::state::Color::Blue => ManaColor::Blue,
        crate::state::Color::Black => ManaColor::Black,
        crate::state::Color::Red => ManaColor::Red,
        crate::state::Color::Green => ManaColor::Green,
    }
}

pub(super) fn current(query: RulesQuery<'_>, object: &ObjectReference) -> Option<i64> {
    let object = query.reference_object(object)?;
    let color = object.designations.iter().rev().find_map(|designation| {
        (designation.kind == CHOSEN_COLOR_DESIGNATION && designation.slot == 0)
            .then_some(&designation.value)
            .and_then(|value| match value {
                TypedValue::Color(color) => Some(*color),
                _ => None,
            })
    });
    Some(color.map_or(ManaColor::Colorless as i64, |color| {
        mana_color(color) as i64
    }))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::CardPack;
    use crate::game::MagicEngine;
    use crate::game::evaluator::RuntimeQueries;
    use crate::state::{
        Color, DesignationOccurrenceId, DesignationState, Duration, RuleTag, RulesSource,
        Timestamp, ZoneKind,
    };
    use vizier_core::{MatchId, PlayerId};

    pub(crate) fn chosen_color_query_reads_only_this_incarnations_color_slot() {
        let pack = CardPack::from_json_lines(r#"{"oracle_id":"00000000-0000-4000-8000-000000001902","name":"Generic Color Source","layout":"normal","type_line":"Artifact","oracle_text":"As this artifact enters, choose a color.\n{T}: Add one mana of the chosen color."}"#).unwrap();
        let card = pack.id_for_name("Generic Color Source").unwrap();
        let mut engine = MagicEngine::new_with_opening_hands(
            MatchId(*b"chosen-color----"),
            [19; 32],
            pack,
            [(PlayerId(1), vec![card; 10]), (PlayerId(2), vec![card; 10])],
            1,
        )
        .unwrap();
        let object = crate::game::test_support::object_in(
            &engine,
            Some(PlayerId(1)),
            ZoneKind::Hand,
            "00000000-0000-4000-8000-000000001902",
        );
        let reference = ObjectReference::Live(object);
        assert_eq!(
            engine.rules_query().object_chosen_color(&reference),
            Some(ManaColor::Colorless as i64)
        );
        for (index, color) in Color::ALL.into_iter().enumerate() {
            engine
                .state
                .objects_mut()
                .get_mut(object)
                .unwrap()
                .designations = [
                DesignationState {
                    id: DesignationOccurrenceId(1),
                    kind: CHOSEN_COLOR_DESIGNATION,
                    slot: 0,
                    value: TypedValue::Color(color),
                    source: RulesSource::Rule(RuleTag(1)),
                    created_at: Timestamp(0),
                    duration: Duration::Permanent,
                },
                DesignationState {
                    id: DesignationOccurrenceId(2),
                    kind: CHOSEN_COLOR_DESIGNATION,
                    slot: 1,
                    value: TypedValue::Color(Color::Green),
                    source: RulesSource::Rule(RuleTag(1)),
                    created_at: Timestamp(0),
                    duration: Duration::Permanent,
                },
            ]
            .into_iter()
            .collect();
            assert_eq!(
                engine.rules_query().object_chosen_color(&reference),
                Some(i64::try_from(index).unwrap())
            );
        }
        assert_eq!(
            engine
                .rules_query()
                .object_chosen_color(&ObjectReference::Live(vizier_core::ObjectId::from_parts(
                    u32::MAX,
                    1
                ))),
            None
        );
    }
}

#[test]
fn recorded_colors_do_not_follow_a_reentered_source() {
    use crate::game::evaluator::RuntimeQueries;
    use crate::game::test_support::{move_to_zone, object_in, setup_battlefield};
    use crate::state::{
        Color, DesignationOccurrenceId, DesignationState, Duration, ObjectRole, RuleTag,
        RulesSource, Timestamp, ZoneKind,
    };
    use vizier_core::{MatchId, PlayerId};
    const ID: &str = "00000000-0000-4000-8000-000000001903";
    super::chosen_color_mana_choice_tests::fixed_and_recorded_choices_offer_only_current_source_outputs();
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000001903","name":"Generic Color Vessel","layout":"normal","type_line":"Artifact","oracle_text":"As this artifact enters, choose a color.\n{T}: Add one mana of the chosen color."}"#;
    let (mut engine, _, _, objects, _) = setup_battlefield(
        MatchId(*b"color-lifecycle-"),
        &format!("{}\n{source}", crate::game::test_support::CARDS),
        &[ID, ID],
        &[],
    );
    for (index, (object, color)) in objects.iter().zip([Color::Blue, Color::Red]).enumerate() {
        engine
            .state
            .objects_mut()
            .get_mut(*object)
            .unwrap()
            .designations
            .push(DesignationState {
                id: DesignationOccurrenceId(index as u64 + 1),
                kind: CHOSEN_COLOR_DESIGNATION,
                slot: 0,
                value: TypedValue::Color(color),
                source: RulesSource::Rule(RuleTag(1)),
                created_at: Timestamp(0),
                duration: Duration::Permanent,
            });
    }
    assert_eq!(
        engine
            .rules_query()
            .object_chosen_color(&ObjectReference::Live(objects[0])),
        Some(ManaColor::Blue as i64)
    );
    assert_eq!(
        engine
            .rules_query()
            .object_chosen_color(&ObjectReference::Live(objects[1])),
        Some(ManaColor::Red as i64)
    );
    let permanent = engine.state.active_object(objects[0]).unwrap().role.clone();
    move_to_zone(
        &mut engine,
        objects[0],
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        900,
    );
    let hand = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, ID);
    assert_ne!(hand, objects[0]);
    assert_eq!(
        engine
            .rules_query()
            .object_chosen_color(&ObjectReference::Live(objects[0])),
        None
    );
    move_to_zone(
        &mut engine,
        hand,
        ZoneKind::Battlefield,
        None,
        permanent,
        901,
    );
    let returned = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| *object != objects[1])
        .unwrap();
    assert_eq!(
        engine
            .rules_query()
            .object_chosen_color(&ObjectReference::Live(returned)),
        Some(ManaColor::Colorless as i64)
    );
    assert_eq!(
        engine
            .rules_query()
            .object_chosen_color(&ObjectReference::Live(objects[1])),
        Some(ManaColor::Red as i64)
    );
}
