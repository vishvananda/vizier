use super::*;

fn catalog() -> DefinitionCatalog {
    crate::test_packs::supported().catalog
}

#[test]
fn physical_card_roots_reach_owned_rows_shared_tokens_and_all_meld_members() {
    let catalog = catalog();
    let card = catalog.cards.first().unwrap();
    let closure = catalog
        .definition_closure(&BTreeSet::from([card.id]))
        .unwrap();
    assert_eq!(closure.catalog_hash(), catalog.canonical_hash());
    assert!(closure.rows().contains(&DefinitionRow::Card(card.id)));
    assert!(
        closure
            .rows()
            .contains(&DefinitionRow::Face(card.default_face))
    );
    assert!(
        closure
            .rows()
            .contains(&DefinitionRow::Printing(card.printing))
    );
    for &id in &card.components {
        assert!(closure.rows().contains(&DefinitionRow::Component(id)));
    }
    let face = catalog.face(card.default_face).unwrap();
    assert!(
        closure
            .rows()
            .contains(&DefinitionRow::Cost(face.mana_cost))
    );
    for &id in &face.abilities {
        assert!(closure.rows().contains(&DefinitionRow::Ability(id)));
    }
    for token in &catalog.tokens {
        assert!(closure.rows().contains(&DefinitionRow::Token(token.id)));
    }
    assert!(
        closure
            .rows()
            .iter()
            .filter(|row| matches!(row, DefinitionRow::Card(_)))
            .count()
            < catalog.cards.len()
    );
    for card in &catalog.cards {
        if let Some(pair) = catalog.meld_pair(card.id) {
            let selected = catalog
                .definition_closure(&BTreeSet::from([card.id]))
                .unwrap();
            for id in [pair.parts[0], pair.parts[1], pair.result] {
                assert!(selected.rows().contains(&DefinitionRow::Card(id)));
            }
        }
    }
}

/// The engine finds the Ring by its identity, so no owned row names it (rule
/// 701.54c). A card that tempts a player brings it, and no other card does.
#[test]
fn the_ring_travels_with_a_card_that_tempts() {
    let catalog = catalog();
    let ring = catalog
        .cards
        .iter()
        .find(|card| crate::is_ring_emblem(&catalog, card.id))
        .expect("a published card tempts with the Ring");
    let closure = |name: &str| {
        let card = catalog.id_for_name(name).expect("published card");
        catalog.definition_closure(&BTreeSet::from([card])).unwrap()
    };
    let plain = closure("Lightning Bolt");
    assert!(!plain.rows().contains(&DefinitionRow::Card(ring.id)));
    let tempting = closure("Call of the Ring");
    assert!(tempting.rows().contains(&DefinitionRow::Card(ring.id)));
    let face = catalog.face(ring.default_face).unwrap();
    assert!(!face.abilities.is_empty());
    for &ability in &face.abilities {
        assert!(tempting.rows().contains(&DefinitionRow::Ability(ability)));
    }
}

#[test]
fn all_card_roots_cover_the_owned_graph_without_changing_the_catalog() {
    let catalog = catalog();
    let before = catalog.canonical_hash();
    let roots = catalog.cards.iter().map(|card| card.id).collect();
    let closure = catalog.definition_closure(&roots).unwrap();
    for face in &catalog.faces {
        assert!(closure.rows().contains(&DefinitionRow::Face(face.id)));
    }
    for ability in &catalog.abilities {
        assert!(closure.rows().contains(&DefinitionRow::Ability(ability.id)));
    }
    for token in &catalog.tokens {
        assert!(closure.rows().contains(&DefinitionRow::Token(token.id)));
    }
    for component in &catalog.components {
        assert!(
            closure
                .rows()
                .contains(&DefinitionRow::Component(component.id))
        );
    }
    for printing in &catalog.printings {
        assert!(
            closure
                .rows()
                .contains(&DefinitionRow::Printing(printing.id))
        );
    }
    assert_eq!(
        closure
            .rows()
            .iter()
            .filter(|row| matches!(row, DefinitionRow::Card(_)))
            .count(),
        catalog.cards.len()
    );
    assert_eq!(catalog.canonical_hash(), before);
    assert_eq!(closure, catalog.definition_closure(&roots).unwrap());
}

#[test]
fn malformed_roots_alternative_costs_and_missing_programs_fail_closed() {
    let mut catalog = catalog();
    let card = catalog.cards.first().unwrap().id;
    let missing = CardDefId::from_index(u32::MAX);
    assert_eq!(
        catalog
            .definition_closure(&BTreeSet::from([missing]))
            .unwrap_err(),
        ClosureError::MissingDefinition(DefinitionRow::Card(missing))
    );
    let face = catalog.card(card).unwrap().default_face;
    let cost = CostExprId::from_index(u32::MAX);
    catalog.faces[usize::try_from(face.index()).unwrap()].bestow_cost = Some(cost);
    assert_eq!(
        catalog
            .definition_closure(&BTreeSet::from([card]))
            .unwrap_err(),
        ClosureError::MissingDefinition(DefinitionRow::Cost(cost))
    );
    let mut catalog = self::catalog();
    let ability = catalog.abilities.first().unwrap().id;
    let program = ProgramId::from_index(u32::MAX);
    catalog.abilities[usize::try_from(ability.index()).unwrap()]
        .programs
        .resolution = Some(program);
    let root = match catalog.ability(ability).unwrap().owner {
        crate::AbilityOwner::Face(face) => catalog.face(face).unwrap().card,
        crate::AbilityOwner::Token(_) => card,
    };
    assert_eq!(
        catalog
            .definition_closure(&BTreeSet::from([root]))
            .unwrap_err(),
        ClosureError::MissingDefinition(DefinitionRow::Program(program))
    );
}

#[test]
fn modal_and_resolution_dependencies_include_needed_rows_and_exclude_unrelated_rows() {
    use crate::{
        AbilityOwner, ModeChoiceDefinition, ModeDefinition, ResolutionPaymentCost,
        ResolutionPaymentDefinition, ResolutionPaymentOutcome, TriggerPlayer,
    };
    let mut catalog = catalog();
    let (ability, root) = catalog
        .abilities
        .iter()
        .find_map(|ability| match ability.owner {
            AbilityOwner::Face(face) => Some((ability.id, catalog.face(face).unwrap().card)),
            AbilityOwner::Token(_) => None,
        })
        .unwrap();
    let costs = (0..3)
        .map(|offset| {
            CostExprId::from_index(u32::try_from(catalog.costs.index_extent() + offset).unwrap())
        })
        .collect::<Vec<_>>();
    let program = ProgramId::from_index(u32::try_from(catalog.programs.index_extent()).unwrap());
    let cost = catalog.costs.first().unwrap().clone();
    catalog.costs.append(&mut vec![cost; 3]);
    let first = catalog.programs.first().unwrap().clone();
    catalog.programs.push(first);
    let row = &mut catalog.abilities[usize::try_from(ability.index()).unwrap()];
    row.mode_choice = Some(Box::new(ModeChoiceDefinition {
        chooser: crate::ModeChooser::default(),
        branch: None,
        unchosen: None,
        commander_both: false,
        maximum_condition: None,
        allow_repetition: false,
        weights: Vec::new(),
        spree_costs: vec![costs[0]],
        cleave: None,
        awaken: None,
        overload: None,
        escalate: None,
        entwine: None,
        minimum: 1,
        maximum: 1,
        modes: vec![ModeDefinition {
            resolution_object_choice: None,
            continuous_programs: vec![],
            token_definitions: vec![],
            ordinal: 1,
            targets: vec![],
            program,
        }],
    }));
    row.resolution_payment = Some(Box::new(ResolutionPaymentDefinition {
        cost: ResolutionPaymentCost::Fixed(costs[1]),
        payer: TriggerPlayer::AbilityController,
        effect_on: ResolutionPaymentOutcome::Paid,
        preparation_program: Some(program),
        alternate_program: None,
    }));
    let selected = catalog.definition_closure(&BTreeSet::from([root])).unwrap();
    assert!(selected.rows().contains(&DefinitionRow::Cost(costs[0])));
    assert!(selected.rows().contains(&DefinitionRow::Cost(costs[1])));
    assert!(!selected.rows().contains(&DefinitionRow::Cost(costs[2])));
    assert!(selected.rows().contains(&DefinitionRow::Program(program)));
}
