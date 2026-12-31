//! Magic's current controlled-creature and devotion counts over shared aggregation.
use super::{EngineFault, query::RulesQuery};
use crate::state::{ObjectReference, ObjectRole, ZoneKind};
use vizier_content_magic::{ManaKind, SubtypeId};
use vizier_core::PlayerId;
use vizier_engine::query_aggregate::{self, Error, Reduction};

pub(super) fn creatures(
    query: RulesQuery<'_>,
    player: PlayerId,
    subtype: i64,
) -> Result<i64, EngineFault> {
    let creature = query
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature");
    let subtype = if subtype == -1 {
        None
    } else {
        let id = SubtypeId::from_index(
            u32::try_from(subtype).map_err(|_| EngineFault::ProgramEvaluation)?,
        );
        query
            .pack
            .catalog()
            .registries
            .subtypes
            .get(id)
            .ok_or(EngineFault::Characteristics)?;
        Some(id)
    };
    aggregate(query, player, |id| {
        let current = query
            .current_characteristics(id)
            .map_err(|_| EngineFault::Characteristics)?;
        Ok(i64::from(subtype.map_or_else(
            || creature.is_some_and(|ty| current.type_line.card_types.contains(&ty)),
            |ty| current.type_line.subtypes.contains(&ty),
        )))
    })
}

pub(super) fn devotion(
    query: RulesQuery<'_>,
    player: PlayerId,
    color: i64,
) -> Result<i64, EngineFault> {
    // One bit for each color of the devotion (rule 700.5). A symbol of two of
    // the colors counts once.
    let kinds = [
        (1, ManaKind::White),
        (2, ManaKind::Blue),
        (4, ManaKind::Black),
        (8, ManaKind::Red),
        (16, ManaKind::Green),
    ];
    if !(1..32).contains(&color) {
        return Err(EngineFault::ProgramEvaluation);
    }
    // Devotion is settled after copy, control and text changes but before
    // types, colors or ability changes (rule 700.5a). The bonus names all
    // colors, so text substitutions cannot change it. Asking for the full
    // characteristics here would depend on the devotion being computed.
    aggregate_controlled(query, player, |id| {
        let bonus = devotion_bonus(query, id)?;
        let cost = query.object_reference_mana_cost(&ObjectReference::Live(id));
        let Some(cost) = cost else {
            return Ok(bonus);
        };
        let cost = query
            .pack
            .catalog()
            .cost(cost)
            .ok_or(EngineFault::Characteristics)?;
        let symbols = i64::try_from(
            cost.symbols
                .iter()
                .filter(|symbol| {
                    kinds.iter().any(|(bit, kind)| {
                        color & bit != 0
                            && vizier_content_magic::mana_symbol_count::has_color(symbol, *kind)
                    })
                })
                .count(),
        )
        .map_err(|_| EngineFault::ProgramEvaluation)?;
        bonus
            .checked_add(symbols)
            .ok_or(EngineFault::ProgramEvaluation)
    })
}

/// Count each instance once per query, independent of the number of bits
/// in its mask. A copy without a mana cost can still have a bonus.
fn devotion_bonus(query: RulesQuery<'_>, id: vizier_core::ObjectId) -> Result<i64, EngineFault> {
    let object = query.object(id).ok_or(EngineFault::Characteristics)?;
    let catalog = query.pack.catalog();
    let abilities = crate::state::copiable_ability_ids(object, catalog, query.characteristic_rules)
        .map_err(|_| EngineFault::Characteristics)?;
    vizier_content_magic::mana_symbol_count::devotion_bonus(catalog, &abilities)
        .ok_or(EngineFault::Characteristics)
}

/// [`aggregate`] over controllers that layer 2 alone decides.
fn aggregate_controlled(
    query: RulesQuery<'_>,
    player: PlayerId,
    mut value: impl FnMut(vizier_core::ObjectId) -> Result<i64, EngineFault>,
) -> Result<i64, EngineFault> {
    query_aggregate::integer(
        query.objects_in(query.location(ZoneKind::Battlefield, None)),
        None,
        Reduction::Sum,
        |id| {
            let Some(ObjectRole::Permanent(permanent)) =
                query.object(*id).map(|object| &object.role)
            else {
                return Ok(None);
            };
            if permanent.phased_out
                || query
                    .current_controller(*id)
                    .map_err(|_| EngineFault::Characteristics)?
                    != Some(player)
            {
                return Ok(None);
            }
            value(*id).map(Some)
        },
    )
    .map_err(|error| match error {
        Error::Query(error) => error,
        Error::CollectionBound | Error::Overflow => EngineFault::ProgramEvaluation,
    })
}

fn aggregate(
    query: RulesQuery<'_>,
    player: PlayerId,
    mut value: impl FnMut(vizier_core::ObjectId) -> Result<i64, EngineFault>,
) -> Result<i64, EngineFault> {
    query_aggregate::integer(
        query.objects_in(query.location(ZoneKind::Battlefield, None)),
        None,
        Reduction::Sum,
        |id| {
            let Some(ObjectRole::Permanent(permanent)) =
                query.object(*id).map(|object| &object.role)
            else {
                return Ok(None);
            };
            if permanent.phased_out
                || query
                    .current_characteristics(*id)
                    .map_err(|_| EngineFault::Characteristics)?
                    .controller
                    != Some(player)
            {
                return Ok(None);
            }
            value(*id).map(Some)
        },
    )
    .map_err(|error| match error {
        Error::Query(error) => error,
        Error::CollectionBound | Error::Overflow => EngineFault::ProgramEvaluation,
    })
}

#[cfg(test)]
#[path = "devotion_bonus_tests.rs"]
mod devotion_bonus_tests;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn copied_mana_cost_is_bound_before_the_source_changes() {
        use crate::state::{
            CopyState, ObjectReference, Representation, Timestamp, derive_copiable_values,
        };
        use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup};
        use vizier_core::MatchId;
        let pack = CardPack::from_json_lines(concat!(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000d1b1","name":"Generic Black Body","layout":"normal","type_line":"Creature","mana_cost":"{B}{B}","power":"2","toughness":"3","oracle_text":""}"#,
            "\n",
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000d1b2","name":"Generic Blue Body","layout":"normal","type_line":"Creature","mana_cost":"{U}","power":"2","toughness":"3","oracle_text":""}"#,
        )).unwrap();
        let black = pack
            .id_for_oracle("00000000-0000-4000-8000-00000000d1b1")
            .unwrap();
        let blue = pack
            .id_for_oracle("00000000-0000-4000-8000-00000000d1b2")
            .unwrap();
        let cards = [black, blue].map(|definition| PuzzleCard {
            definition,
            owner: PlayerId(1),
            zone: ZoneKind::Battlefield,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        });
        let mut engine = MagicEngine::new_puzzle(
            MatchId(*b"draw-life-copy01"),
            [42; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards: cards.to_vec(),
            },
        )
        .unwrap();
        let objects = engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .to_vec();
        let source = objects[0];
        let copy = objects[1];
        let black_values = derive_copiable_values(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            source,
        )
        .unwrap();
        let blue_values = derive_copiable_values(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            copy,
        )
        .unwrap();
        let set_copy = |engine: &mut MagicEngine, object, values, from| {
            let Representation::CardLike(card) = &mut engine
                .state
                .objects_mut()
                .get_mut(object)
                .unwrap()
                .representation
            else {
                panic!("card");
            };
            card.copy = Some(Box::new(CopyState {
                copiable: values,
                copied_from: ObjectReference::Live(from),
                creator: None,
                established_at: Timestamp(1),
                beneath: Vec::new(),
                other_face: None,
                other_face_nonmodal: false,
            }));
        };
        set_copy(&mut engine, copy, black_values.clone(), source);
        set_copy(&mut engine, source, blue_values, copy);
        assert_eq!(devotion(engine.rules_query(), PlayerId(1), 4).unwrap(), 2);
        assert_eq!(
            engine
                .rules_query()
                .object_reference_mana_cost(&ObjectReference::Live(copy)),
            black_values.mana_cost
        );
        {
            let Representation::CardLike(card) = &mut engine
                .state
                .objects_mut()
                .get_mut(copy)
                .unwrap()
                .representation
            else {
                panic!("card");
            };
            card.face.face_down = Some(crate::game::morph::MORPH_FACE_DOWN);
        }
        let hidden_values = derive_copiable_values(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            copy,
        )
        .unwrap();
        assert_eq!(hidden_values.mana_cost, None);
        assert_eq!(devotion(engine.rules_query(), PlayerId(1), 4).unwrap(), 0);
    }

    pub(crate) fn devotion_counts_each_colored_symbol_once() {
        use vizier_content_magic::ManaSymbol;
        for color in [
            ManaKind::White,
            ManaKind::Blue,
            ManaKind::Black,
            ManaKind::Red,
            ManaKind::Green,
        ] {
            for symbol in [
                ManaSymbol::Kind(color),
                ManaSymbol::Phyrexian(color),
                ManaSymbol::GenericHybrid(2, color),
                ManaSymbol::Hybrid(color, color),
            ] {
                assert!(vizier_content_magic::mana_symbol_count::has_color(
                    &symbol, color
                ));
            }
            for symbol in [
                ManaSymbol::Variable,
                ManaSymbol::Snow,
                ManaSymbol::Generic(9),
                ManaSymbol::Kind(ManaKind::Colorless),
            ] {
                assert!(!vizier_content_magic::mana_symbol_count::has_color(
                    &symbol, color
                ));
            }
        }
        assert!(vizier_content_magic::mana_symbol_count::has_color(
            &ManaSymbol::Hybrid(ManaKind::White, ManaKind::Black),
            ManaKind::Black
        ));
        assert!(!vizier_content_magic::mana_symbol_count::has_color(
            &ManaSymbol::Hybrid(ManaKind::White, ManaKind::Black),
            ManaKind::Green
        ));
    }
}
