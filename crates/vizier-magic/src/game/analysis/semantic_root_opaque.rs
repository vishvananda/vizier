//! Identity-free objects exist only inside a cost root. No physical card,
//! printed face, component or hypothetical successor is assigned to them.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    AnalysisHandle, CardPack, MagicEngine, MagicEventKind, ObjectId, RegionPlacement, RootBinder,
    SemanticObjectState, SemanticRootHypothesis, SemanticSetup, SimulationError, cost_root,
    retained, root_designations, setup_error,
};
use crate::state::{
    CardLikeRepresentation, CardSubstrate, EffectKind, FaceOrientation, FaceState,
    ObjectProvenance, ObjectState, Representation, RuleQueryKind, RulesSource, TypedValue,
    ZoneKind,
};
use crate::{SemanticObjectReference, SemanticReferenceGraph, SemanticRowRepresentation};
use std::collections::{BTreeMap, BTreeSet};
use vizier_core::DenseId;

/// Install the viewer's retained definition knowledge for face-down permanents
/// that their graph describes and whose controller does not already grant it.
pub(super) fn install_battlefield_knowledge(
    setup: &mut SemanticSetup,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(), SimulationError> {
    let engine = setup.engine();
    let known = graph
        .battlefield
        .iter()
        .filter(|row| {
            row.representation
                .known()
                .is_some_and(|card| card.face.face_down.is_some())
                && !row.characteristics.controller.is_some_and(|controller| {
                    engine.viewer_controls_player(graph.viewer, controller)
                })
        })
        .map(|row| {
            bindings
                .get(&row.handle)
                .copied()
                .ok_or(SimulationError::InvalidObservation)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let source = RulesSource::Rule(crate::state::SEMANTIC_SETUP_RULE);
    if let Some(event) = crate::game::knowledge::objects_mutation(
        engine.rules_query(),
        &source,
        graph.viewer,
        &known,
    )
    .map_err(|_| SimulationError::InvalidObservation)?
    {
        setup.stage(vec![event]).map_err(setup_error)?;
    }
    Ok(())
}

/// Restore the recipient's right to keep looking at each observed face-down
/// card in exile (rule 406.3). A prior controller keeps that knowledge after
/// the source changes hands or leaves. The grant of a Hideaway card names the
/// Hideaway rule.
pub(super) fn install_exile_knowledge(
    setup: &mut SemanticSetup,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(), SimulationError> {
    // The hypothesis may give an opaque row a different physical card. Its
    // looker still knows that hypothesized card when acting in this root.
    let grants = crate::game::play_permission::records_view::hidden_cards(
        graph,
        setup.engine().card_pack(),
    )?;
    let mut others = BTreeMap::<_, BTreeSet<_>>::new();
    for (handle, player) in grants {
        if player != graph.viewer {
            others.entry(player).or_default().insert(handle);
        }
    }
    for (player, cards) in others {
        install_looked_cards(setup, player, &cards, bindings)?;
    }
    let hideaway = crate::game::library_top_reorder::hideaway::HIDEAWAY;
    let facedown = crate::game::face_down_cast::FACE_DOWN_EXILED_CARD;
    let known = graph
        .zones
        .iter()
        .flat_map(|zone| &zone.cards)
        .filter_map(|row| {
            (matches!(row.representation, SemanticRowRepresentation::Known(_))
                && row.representation.face_down_rule() == Some(facedown))
            .then_some(row.handle)
        })
        .collect::<BTreeSet<_>>();
    if known.is_empty() {
        return Ok(());
    }
    let engine = setup.engine();
    let exile = engine.location(ZoneKind::Exile, None);
    let mut cards = BTreeSet::new();
    for effect in &graph.effects {
        let EffectKind::Query(query) = &effect.kind else {
            continue;
        };
        let [
            TypedValue::Object(SemanticObjectReference::Present(handle)),
            TypedValue::Integer(_),
        ] = effect.captured.as_slice()
        else {
            continue;
        };
        if query.kind != RuleQueryKind::Permission
            || query.query != hideaway
            || !known.contains(handle)
        {
            continue;
        }
        let object = *bindings
            .get(handle)
            .ok_or(SimulationError::InvalidObservation)?;
        if engine
            .rules_query()
            .object(object)
            .is_none_or(|state| state.location != exile)
        {
            return Err(SimulationError::InvalidObservation);
        }
        cards.insert(object);
    }
    let cards = cards.into_iter().collect::<Vec<_>>();
    if let Some(event) = crate::game::knowledge::objects_mutation(
        engine.rules_query(),
        &RulesSource::Rule(hideaway),
        graph.viewer,
        &cards,
    )
    .map_err(|_| SimulationError::InvalidObservation)?
    {
        setup.stage(vec![event]).map_err(setup_error)?;
    }
    install_looked_cards(setup, graph.viewer, &known, bindings)
}

/// The observed cards that no Hideaway grant covers.
fn install_looked_cards(
    setup: &mut SemanticSetup,
    viewer: vizier_core::PlayerId,
    known: &BTreeSet<AnalysisHandle>,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(), SimulationError> {
    let engine = setup.engine();
    let exile = engine.location(ZoneKind::Exile, None);
    let mut cards = Vec::new();
    for handle in known {
        let object = *bindings
            .get(handle)
            .ok_or(SimulationError::InvalidObservation)?;
        let query = engine.rules_query();
        if query
            .object(object)
            .is_none_or(|state| state.location != exile)
        {
            return Err(SimulationError::InvalidObservation);
        }
        if query.object_knowledge(viewer, object) != crate::state::KnowledgeMask::ALL {
            cards.push(object);
        }
    }
    let source = RulesSource::Rule(crate::state::SEMANTIC_SETUP_RULE);
    if let Some(event) =
        crate::game::knowledge::objects_mutation(engine.rules_query(), &source, viewer, &cards)
            .map_err(|_| SimulationError::InvalidObservation)?
    {
        setup.stage(vec![event]).map_err(setup_error)?;
    }
    Ok(())
}

pub(super) fn cost_row<H>(
    completion: cost_root::RootCompletion<'_>,
    row: &SemanticObjectState<H>,
) -> bool {
    match (completion, &row.representation) {
        (
            cost_root::RootCompletion::Cost(_),
            crate::SemanticRowRepresentation::OpaqueFaceDown(_),
        ) => true,
        (
            cost_root::RootCompletion::Complete,
            crate::SemanticRowRepresentation::Known(_)
            | crate::SemanticRowRepresentation::OpaqueFaceDown(_),
        )
        | (cost_root::RootCompletion::Cost(_), crate::SemanticRowRepresentation::Known(_)) => false,
    }
}

pub(super) fn create(
    setup: &mut SemanticSetup,
    row: &SemanticObjectState<AnalysisHandle>,
    locations: &crate::SemanticLocationBindings,
    binder: &mut RootBinder<'_>,
) -> Result<ObjectId, SimulationError> {
    let id = setup
        .engine()
        .state
        .objects()
        .next_ids_with_limit(1, crate::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| SimulationError::WorkBudget)?[0];
    if binder.objects.insert(row.handle, id).is_some() {
        return Err(SimulationError::InvalidObservation);
    }
    // The last pass installs the records that name an object placed later, such
    // as the land that paid for this permanent.
    let mut immediate = row.clone();
    immediate.designations = super::designations::before_abilities(&row.designations, binder);
    let object = object(setup.engine(), &immediate, locations, binder)?;
    setup
        .stage(vec![MagicEventKind::ObjectCreated {
            object: Box::new(object),
            placement: RegionPlacement::Top,
        }])
        .map_err(setup_error)?;
    Ok(id)
}

pub(super) fn object<H>(
    engine: &MagicEngine,
    row: &SemanticObjectState<H>,
    locations: &crate::SemanticLocationBindings,
    binder: &mut RootBinder<'_>,
) -> Result<ObjectState, SimulationError> {
    let profile = match &row.representation {
        crate::SemanticRowRepresentation::OpaqueFaceDown(profile) => profile,
        crate::SemanticRowRepresentation::Known(_) => {
            return Err(SimulationError::InvalidObservation);
        }
    };
    if !profile.supported_public_profile()
        || !engine.characteristic_rules.supports_face_down(profile.rule)
    {
        return Err(SimulationError::InvalidObservation);
    }
    let id = engine
        .state
        .objects()
        .next_ids_with_limit(1, crate::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| SimulationError::WorkBudget)?[0];
    let location = locations.location(&row.location)?;
    let role = super::super::retained_construction::reconstruct_object_role(
        engine,
        row,
        None,
        location,
        profile.cast_method,
        binder,
        None,
    )?;
    let mut object = ObjectState {
        id,
        game: engine.state.active_game_id(),
        location,
        representation: Representation::CardLike(CardLikeRepresentation {
            substrate: CardSubstrate::Opaque { owner: row.owner },
            face: FaceState {
                // The opaque substrate has no printed face. This storage slot
                // is never a card identity and all face readers must use the
                // face-down rule; durable encoding rejects this substrate.
                face: DenseId::from_index(u32::MAX),
                face_down: Some(profile.rule),
                orientation: FaceOrientation::Normal,
                cast_method: profile.cast_method,
                mask_payment: profile.mask_payment.clone().map(Box::new),
            },
            copy: None,
        }),
        role,
        counters: row.counters.clone(),
        keyword_counter_stamps:
            super::super::retained_construction::restore_keyword_counter_stamps(row, binder)?,
        designations: root_designations(engine, &row.designations, binder, None)?.into(),
        provenance: ObjectProvenance::created(id, engine.state.next_event),
        created_at: engine.state.next_timestamp,
        entered_location_at: engine.state.next_timestamp,
    };
    super::foretell::restore(engine, row, &mut object, binder)?;
    Ok(object)
}

pub(super) fn validate(
    pack: &CardPack,
    completion: cost_root::RootCompletion<'_>,
    hypothesis: &SemanticRootHypothesis,
    rows: &[&SemanticObjectState<AnalysisHandle>],
    spells: &[&SemanticObjectState<AnalysisHandle>],
    successors: &[(&crate::SemanticSnapshotIdentity, retained::Successor<'_>)],
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    let opaque = rows
        .iter()
        .copied()
        .chain(spells.iter().copied())
        .filter(|row| match &row.representation {
            crate::SemanticRowRepresentation::OpaqueFaceDown(_) => true,
            crate::SemanticRowRepresentation::Known(_) => false,
        })
        .map(|row| row.handle)
        .collect::<std::collections::BTreeSet<_>>();
    if matches!(completion, cost_root::RootCompletion::Cost(_)) {
        if !hypothesis.opaque_cards.is_empty() {
            return Err(Error::InvalidObservation);
        }
        for row in rows.iter().copied().chain(spells.iter().copied()) {
            match &row.representation {
                crate::SemanticRowRepresentation::OpaqueFaceDown(profile) => {
                    if !profile.supported_public_profile() {
                        return Err(Error::InvalidObservation);
                    }
                }
                crate::SemanticRowRepresentation::Known(_) => {}
            }
        }
        return Ok(());
    }
    if hypothesis
        .opaque_cards
        .keys()
        .copied()
        .collect::<std::collections::BTreeSet<_>>()
        != opaque
    {
        return Err(Error::OpaqueCardIdentity);
    }
    for row in rows.iter().copied().chain(spells.iter().copied()) {
        match &row.representation {
            crate::SemanticRowRepresentation::OpaqueFaceDown(profile) => {
                let card = hypothesis
                    .opaque_cards
                    .get(&row.handle)
                    .ok_or(Error::OpaqueCardIdentity)?;
                if !profile.permits_card(pack, *card) {
                    return Err(Error::InvalidObservation);
                }
            }
            crate::SemanticRowRepresentation::Known(_) => {}
        }
    }
    for (snapshot, successor) in successors {
        let definition = successor
            .definition(hypothesis)
            .ok_or(Error::IncompleteKnowledge)?;
        match &snapshot.representation {
            crate::SemanticRowRepresentation::Known(_) => {
                if snapshot.representation.card_definition() != Some(definition) {
                    return Err(Error::InvalidObservation);
                }
            }
            crate::SemanticRowRepresentation::OpaqueFaceDown(profile) => {
                if !profile.permits_card(pack, definition) {
                    return Err(Error::InvalidObservation);
                }
            }
        }
    }
    Ok(())
}
