use vizier_core::{ObjectId, PlayerId};

use super::{EngineFault, knowledge, query::RulesQuery};
use crate::state::{ObjectReference, RulesSource, ZoneKind};

pub(super) fn mutations(
    engine: RulesQuery<'_>,
    source: &RulesSource,
    viewer: PlayerId,
    player: PlayerId,
    count: u16,
) -> Result<Vec<crate::state::MagicEventKind>, EngineFault> {
    engine.player(player).ok_or(EngineFault::DrawPlayer)?;
    let library = engine.location(ZoneKind::Library, Some(player));
    let objects: Vec<ObjectId> = engine
        .objects_in(library)
        .iter()
        .rev()
        .take(usize::from(count))
        .copied()
        .collect();
    grant(engine, source, viewer, &objects)
}

pub(super) fn exact_top(
    engine: RulesQuery<'_>,
    player: PlayerId,
    objects: &[ObjectReference],
) -> Result<Vec<ObjectId>, EngineFault> {
    engine.player(player).ok_or(EngineFault::DrawPlayer)?;
    let library = engine.location(ZoneKind::Library, Some(player));
    let contents = engine.objects_in(library);
    if objects.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        || objects.len() > contents.len()
    {
        return Err(EngineFault::ProgramEvaluation);
    }
    contents
        .iter()
        .rev()
        .zip(objects)
        .map(|(top, reference)| match reference {
            ObjectReference::Live(object) if object == top => Ok(*object),
            ObjectReference::Live(_) | ObjectReference::LastKnown(_) => {
                Err(EngineFault::ProgramEvaluation)
            }
        })
        .collect()
}

pub(super) fn grant(
    engine: RulesQuery<'_>,
    source: &RulesSource,
    viewer: PlayerId,
    objects: &[ObjectId],
) -> Result<Vec<crate::state::MagicEventKind>, EngineFault> {
    knowledge::inspected_objects_mutations(
        engine,
        source,
        viewer,
        objects,
        &knowledge::ObjectKnowledgeSpec::SELECTED_POSITION,
    )
}

#[cfg(test)]
pub(super) fn assert_inspecting_target_library_top_grants_only_the_viewer_knowledge() {
    use crate::game::knowledge::ObjectKnowledgeSpec;
    use crate::state::{KnowledgeMask, RuleTag, RulesSource, ZoneKind};
    use crate::{
        CardPack, CommandOrigin, MagicCommandMeta, MagicEngine, MagicOutcome, PuzzleCard,
        PuzzleSetup,
    };
    use vizier_core::{ActorId, ClientCommandId, MatchId};

    const CARDS: &str = r#"{"oracle_id":"f6ea2b1b-1403-4ccd-a23c-48e0e81ceb91","name":"Library Test Card","layout":"normal","mana_cost":"{3}{R}{R}","type_line":"Creature — Orgg","oracle_text":"Trample","keywords":["Trample"],"power":"6","toughness":"6","produced_mana":null}"#;

    super::kinship::assert_type_and_visibility_contract();
    let pack = CardPack::from_json_lines(CARDS).expect("test card pack");
    let card = pack
        .id_for_oracle("f6ea2b1b-1403-4ccd-a23c-48e0e81ceb91")
        .expect("test card");
    let make_card = || PuzzleCard {
        definition: card,
        owner: PlayerId(2),
        zone: ZoneKind::Library,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut engine = MagicEngine::new_puzzle(
        MatchId(*b"library-inspect!"),
        [91; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![make_card(), make_card(), make_card()],
        },
    )
    .expect("puzzle engine");
    let initial = engine.state.clone();
    let library = engine.location(ZoneKind::Library, Some(PlayerId(2)));
    let cards = engine.objects_in(library).to_vec();
    assert!(cards.iter().all(|object| {
        engine.rules_query().object_knowledge(PlayerId(1), *object) == KnowledgeMask(0)
    }));

    let source = RulesSource::Rule(RuleTag(905));
    let events = mutations(engine.rules_query(), &source, PlayerId(1), PlayerId(2), 3)
        .expect("library inspection events");
    assert!(matches!(
        engine.commit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(1),
                actor: ActorId(101),
                player: PlayerId(1),
                base_revision: engine.state.revision,
                origin: CommandOrigin::System,
            },
            source,
            events,
        ),
        MagicOutcome::Committed(_)
    ));

    assert_eq!(engine.objects_in(library), cards);
    assert!(cards.iter().all(|object| {
        engine.rules_query().object_knowledge(PlayerId(1), *object)
            == ObjectKnowledgeSpec::SELECTED_POSITION.facts
    }));
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}
