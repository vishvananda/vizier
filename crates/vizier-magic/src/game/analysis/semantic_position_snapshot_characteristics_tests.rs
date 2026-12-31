use super::scalars::action;
use super::*;
use crate::state::{CurrentCharacteristics, LastKnownId, ObjectReference};
use crate::{SimulationActionKind, SimulationTarget};

fn captured(engine: &MagicEngine) -> LastKnownId {
    let stack = engine.objects_in(engine.location(ZoneKind::Stack, None))[0];
    let ObjectRole::StackAbility(ability) = &engine.rules_query().object(stack).unwrap().role
    else {
        panic!("ability");
    };
    let ObjectReference::LastKnown(id) = ability.source else {
        panic!("snapshot");
    };
    id
}

fn grown() -> SemanticPosition {
    let position = super::references::initial_with_growth(false, true);
    let context = position.context(PlayerId(1)).unwrap();
    let source = context
        .view
        .battlefield
        .iter()
        .find(|card| {
            card.definition
                == crate::VisiblePermanentDefinition::Card(
                    position
                        .position
                        .engine
                        .pack
                        .id_for_name("Prodigal Sorcerer")
                        .unwrap(),
                )
        })
        .unwrap();
    let source = context.handle(source.handle).unwrap();
    let growth = hand(context)[0];
    let position = action(&position, SimulationActionKind::Cast(growth));
    let position = super::references::choose_target(&position, SimulationTarget::Card(source));
    let position = action(
        &action(&position, SimulationActionKind::Pass),
        SimulationActionKind::Pass,
    );
    let object = position
        .context(PlayerId(1))
        .unwrap()
        .object(source)
        .unwrap();
    assert_eq!(
        position
            .position
            .engine
            .rules_query()
            .current_characteristics(object)
            .unwrap()
            .power,
        Some(4.into())
    );
    super::references::bounce_from(&position, false)
}

#[test]
fn semantic_snapshot_characteristics_keep_real_growth_after_source_returns_to_hand() {
    let position = grown();
    let engine = &position.position.engine;
    let original = engine.serialization_record();
    let snapshot = engine.rules_query().last_known(captured(engine)).unwrap();
    let returned = hand(position.context(PlayerId(1)).unwrap())[0];
    let returned = position
        .context(PlayerId(1))
        .unwrap()
        .object(returned)
        .unwrap();
    assert_eq!(
        engine
            .rules_query()
            .current_characteristics(returned)
            .unwrap()
            .power,
        Some(1.into())
    );
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = position.references(viewer).unwrap();
        assert_eq!(graph.snapshots.len(), 1);
        let characteristics = &graph.snapshots[0].characteristics;
        assert_eq!(characteristics, &*snapshot.characteristics);
        assert_eq!(characteristics.power, Some(4.into()));
        assert_eq!(characteristics.toughness, Some(4.into()));
    }
    // Exporting historical characteristics leaves ordinary ability resolution
    // and the source engine unchanged. This is not yet a full root import.
    let next = action(
        &action(&position, SimulationActionKind::Pass),
        SimulationActionKind::Pass,
    );
    assert_eq!(
        next.position.engine.player(PlayerId(2)).unwrap().life.get(),
        19
    );
    assert_eq!(engine.serialization_record(), original);
}

#[test]
fn semantic_snapshot_characteristics_reject_bad_content_controller_and_excess() {
    let position = super::references::bounced(false, false);
    let original = &position.position.engine;
    let id = captured(original);
    let reject = |edit: fn(&mut CurrentCharacteristics), expected| {
        let mut engine = (**original).clone();
        std::sync::Arc::make_mut(&mut engine.state.last_known)
            .edit(id, |snapshot| edit(&mut snapshot.characteristics));
        assert_eq!(engine.semantic_reference_graph(PlayerId(1)), Err(expected));
    };
    reject(
        |value| value.controller = Some(PlayerId(99)),
        SimulationError::IncompleteKnowledge,
    );
    reject(
        |value| {
            value
                .abilities
                .push(vizier_content_magic::AbilityDefId::from_index(u32::MAX));
        },
        SimulationError::IncompleteKnowledge,
    );
    reject(
        |value| value.abilities = vec![value.abilities[0]; 1025].into(),
        SimulationError::WorkBudget,
    );
    // Bounds precede content iteration, including when both are invalid.
    reject(
        |value| {
            value.abilities =
                vec![vizier_content_magic::AbilityDefId::from_index(u32::MAX); 1025].into();
        },
        SimulationError::WorkBudget,
    );
    reject(
        |value| {
            value.mana_replacements = vec![
                (
                    vizier_content_magic::BasicLandType::Island,
                    vizier_content_magic::ManaColor::Blue
                );
                1025
            ];
        },
        SimulationError::WorkBudget,
    );
    reject(
        |value| value.landwalk_land_types = vec![vizier_content_magic::LandType::Forest; 1025],
        SimulationError::WorkBudget,
    );
    reject(
        |value| {
            value.landwalk_snow_land_types = vec![vizier_content_magic::LandType::Swamp; 1025];
        },
        SimulationError::WorkBudget,
    );
}

#[test]
fn semantic_snapshot_characteristics_preserve_order_and_optional_values() {
    use crate::state::{Color, TextWordSubstitution};
    use vizier_content_magic::{BasicLandType, ManaColor};
    let position = super::references::bounced(false, false);
    let mut engine = (*position.position.engine).clone();
    let id = captured(&engine);
    // Typed component perturbation checks lossless mapping, not a claim that
    // this particular Sorcerer acquired these facts through a legal card history.
    std::sync::Arc::make_mut(&mut engine.state.last_known).edit(id, |snapshot| {
        let value = &mut snapshot.characteristics;
        value.controller = Some(PlayerId(2));
        value.power = Some((-3).into());
        value.toughness = None;
        value.loyalty = Some(0.into());
        value.defense = Some(7.into());
        value.text_substitutions = vec![
            TextWordSubstitution::Color {
                from: Color::Blue,
                to: Color::Red,
            },
            TextWordSubstitution::Color {
                from: Color::Red,
                to: Color::Green,
            },
            TextWordSubstitution::BasicLandType {
                from: BasicLandType::Island,
                to: BasicLandType::Forest,
            },
        ];
        let first_sub = value.text_substitutions[0];
        value.text_substitutions.push(first_sub);
        value.mana_replacements = vec![
            (BasicLandType::Island, ManaColor::Blue),
            (BasicLandType::Forest, ManaColor::Colorless),
            (BasicLandType::Island, ManaColor::Blue),
        ];
        value.landwalk_land_types = vec![
            vizier_content_magic::LandType::Plains,
            vizier_content_magic::LandType::Forest,
        ];
        value.landwalk_snow_land_types = vec![vizier_content_magic::LandType::Island];
    });
    let expected = engine
        .rules_query()
        .last_known(id)
        .unwrap()
        .characteristics
        .clone();
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            engine.semantic_reference_graph(viewer).unwrap().snapshots[0].characteristics,
            *expected
        );
    }
}

#[test]
fn semantic_snapshot_characteristics_agree_with_production_structural_validation() {
    use crate::state::StateValidationError;
    use vizier_core::ValidateDomain;
    let position = super::references::bounced(false, false);
    let original = &position.position.engine;
    original.state.validate().unwrap();
    let id = captured(original);
    let mut engine = (**original).clone();
    std::sync::Arc::make_mut(&mut engine.state.last_known).edit(id, |snapshot| {
        let ability = snapshot.characteristics.abilities[0];
        snapshot.characteristics.abilities.push(ability);
    });
    // The same ability can be granted by two separate matching cards.
    // Both structural validation and recipient export retain both instances.
    crate::state::validate_pinned_content(&engine.state, &engine.pack).unwrap();
    engine.state.validate().unwrap();
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            engine.semantic_reference_graph(viewer).unwrap().snapshots[0]
                .characteristics
                .abilities
                .as_slice(),
            engine
                .rules_query()
                .last_known(id)
                .unwrap()
                .characteristics
                .abilities
                .as_slice()
        );
    }
    // This fixture has no keyword catalog. Test multiplicity independently from
    // content membership through the exact structural validator both paths use.
    let mut characteristics = original
        .rules_query()
        .last_known(id)
        .unwrap()
        .characteristics
        .clone();
    let keyword = vizier_content_magic::KeywordAbilityId::from_index(0);
    characteristics.keywords = [keyword].into();
    crate::state::validate_snapshot_characteristics(&characteristics, |_| true).unwrap();
    characteristics.keywords.push(keyword);
    crate::state::validate_snapshot_characteristics(&characteristics, |_| true).unwrap();
    characteristics
        .keywords
        .insert(0, vizier_content_magic::KeywordAbilityId::from_index(1));
    crate::state::validate_snapshot_characteristics(&characteristics, |_| true).unwrap();
    characteristics.abilities = [
        vizier_content_magic::AbilityDefId::from_index(1),
        vizier_content_magic::AbilityDefId::from_index(0),
    ]
    .into();
    assert_eq!(
        crate::state::validate_snapshot_characteristics(&characteristics, |_| true),
        Err(StateValidationError::InvalidLastKnown)
    );
}
