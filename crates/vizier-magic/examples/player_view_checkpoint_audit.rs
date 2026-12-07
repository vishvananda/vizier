//! Export and round-trip saved live checkpoints without enumerating or searching.
//! Run with the checkpoint paths as arguments; `VIZIER_VIEW_AUDIT_DETAILS` prints
//! authoritative diagnostics for local debugging, never recipient delivery.

use std::collections::BTreeMap;
use std::error::Error;

use vizier_core::{Hash256, PlayerId};
use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic::state::ZoneKind;
use vizier_magic::{
    CardPack, MagicEngine, SemanticLocation, SemanticRegionHandle, ViewerProjection,
};

const PACK: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cardpacks/supported-playtest.vzc"
));

fn main() -> Result<(), Box<dyn Error>> {
    let pack = CardPack::from_artifact(PACK).map_err(|error| format!("{error:?}"))?;
    let details = std::env::var_os("VIZIER_VIEW_AUDIT_DETAILS").is_some();
    for path in std::env::args().skip(1) {
        println!("checkpoint: {path}");
        let bytes = std::fs::read(&path)?;
        if details {
            vizier_magic::fault_capture::arm();
        }
        let engine = match vizier_magic_wire::decode_checkpoint_bytes(&bytes, pack.clone()) {
            Ok(engine) => engine,
            Err(error) => {
                let Ok(state) = vizier_magic_wire::decode_snapshot_bytes(&bytes, &pack) else {
                    println!("checkpoint: {error:?}");
                    if details {
                        println!("restore notes: {:?}", vizier_magic::fault_capture::notes());
                        vizier_magic::fault_capture::disarm();
                    }
                    continue;
                };
                MagicEngine::from_serialization_record(
                    pack.clone(),
                    vizier_magic::MagicEngineRecord {
                        initial_state: state.clone(),
                        journal_base_state: None,
                        state,
                        idempotency: BTreeMap::new(),
                        batches: Vec::new(),
                        had_committed_batch: false,
                        last_priority_grant_cause: vizier_magic::PriorityGrantCause::TurnBoundary,
                        in_flight: None,
                        boundary_work: None,
                        work_budget: vizier_magic::DEFAULT_WORK_BUDGET,
                    },
                )?
            }
        };
        if details {
            vizier_magic::fault_capture::disarm();
        }
        if details {
            for (id, object) in engine.state().active_objects() {
                if let Some(definition) = object
                    .representation
                    .card_like()
                    .and_then(vizier_magic::state::CardLikeRepresentation::card_definition)
                {
                    println!(
                        "card {id:?}: {:?} {:?}",
                        pack.name_for_definition(definition),
                        object.location
                    );
                }
                if matches!(
                    object.role,
                    vizier_magic::state::ObjectRole::StackAbility(_)
                        | vizier_magic::state::ObjectRole::Spell(_)
                ) {
                    println!("stack role {id:?}: {:?}", object.role);
                    if let vizier_magic::state::ObjectRole::StackAbility(ability) = &object.role {
                        let catalog = pack.catalog();
                        println!(
                            "stack definition: {:?}",
                            catalog.ability(ability.definition)
                        );
                        if let Some(source) = catalog
                            .linked_ability_with_role(
                                ability.definition,
                                vizier_content_magic::AbilityLinkRole::LinkedReference,
                            )
                            .and_then(|id| catalog.ability(id))
                        {
                            println!("linked source: {source:?}");
                            println!(
                                "linked source program: {:?}",
                                source
                                    .programs
                                    .resolution
                                    .and_then(|id| catalog.program(id))
                            );
                        }
                        println!("stack program: {:?}", catalog.program(ability.program));
                    }
                }
            }
            for (id, snapshot) in engine.state().serialization_record().last_known.iter() {
                let card = snapshot
                    .object
                    .representation
                    .card_like()
                    .and_then(vizier_magic::state::CardLikeRepresentation::card_definition)
                    .and_then(|definition| pack.name_for_definition(definition));
                println!(
                    "retained role {id:?}: {card:?} {:?} {:?}",
                    snapshot.object.location, snapshot.object.role
                );
            }
            for (id, effect) in engine.state().active_effects() {
                println!("effect {id:?}: {effect:?}");
            }
            for (_, flow) in engine.state().root_instance().flows.iter() {
                println!("queue: {:?}", flow.pending_triggers);
                for trigger in &flow.pending_triggers {
                    let vizier_magic::state::PendingTriggerOrigin::Card {
                        ability, program, ..
                    } = trigger.origin
                    else {
                        continue;
                    };
                    println!("definition: {:?}", pack.catalog().ability(ability));
                    if let Some(program) = pack.catalog().program(program) {
                        println!("captures: {:?}", program.captures);
                    }
                }
            }
            println!("in flight: {:?}", engine.serialization_record().in_flight);
            println!("native payment: {:?}", engine.pending_payment());
            let actor = engine.semantic_actor();
            let projected = engine.project(actor);
            for permanent in &projected.battlefield {
                let name = match permanent.definition {
                    vizier_magic::VisiblePermanentDefinition::Card(id) => {
                        pack.name_for_definition(id)
                    }
                    _ => None,
                };
                println!(
                    "permanent {} {name:?}: power {:?}, toughness {:?}, tapped {}",
                    permanent.handle, permanent.power, permanent.toughness, permanent.tapped
                );
            }
            println!("combat: {:?}", projected.combat);
            println!(
                "legacy actor {actor:?} prompts: replacement {:?}, damage {:?}, trigger {:?}, decision {:?}, payment {:?}, actions {:?}",
                projected.replacement,
                projected.damage_order,
                projected.trigger_order,
                projected.decision,
                projected.payment,
                projected.actions
            );
            println!(
                "native actions: {:?}",
                vizier_magic::bot_search::SearchPosition::legal_actions(
                    &engine.omniscient_search_root(),
                    1024
                )
                .map(|actions| (actions.actions.len(), actions.complete))
            );
            println!(
                "boundary: {:?}",
                engine.serialization_record().boundary_work
            );
        }
        for player in [PlayerId(1), PlayerId(2)] {
            audit(&engine, &pack, player, details)?;
        }
    }
    Ok(())
}

fn audit(
    engine: &MagicEngine,
    pack: &CardPack,
    player: PlayerId,
    details: bool,
) -> Result<(), Box<dyn Error>> {
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: player,
            rules: pack.ruleset().hash(),
            content: pack.canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .map_err(|error| format!("{error:?}"))?;
    if details {
        vizier_magic::fault_capture::arm();
    }
    let mut projection = ViewerProjection::for_player_view(player, 1);
    let view = match engine.player_view(&mut projection, cursor, |player, kind: ZoneKind| {
        Some(SemanticLocation {
            region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
            container: None,
        })
    }) {
        Ok(view) => view,
        Err(error) => {
            println!("view {} export: {error:?}", player.0);
            if details {
                println!("export notes: {:?}", vizier_magic::fault_capture::notes());
                vizier_magic::fault_capture::disarm();
                println!("legacy payment: {:?}", engine.project(player).payment);
                match engine.semantic_reference_graph(player) {
                    Ok(graph) => println!("graph payment: {:?}", graph.pending_payment),
                    Err(error) => println!("graph export: {error:?}"),
                }
            }
            return Ok(());
        }
    };
    if details {
        vizier_magic::fault_capture::disarm();
    }
    let bytes = match vizier_magic_wire::encode_player_view(&view) {
        Ok(bytes) => bytes,
        Err(error) => {
            println!("view {} encode: {error:?}", player.0);
            return Ok(());
        }
    };
    match vizier_magic_wire::decode_player_view(&bytes, pack) {
        Ok(decoded) if decoded == view => println!("view {}: round trip", player.0),
        Ok(_) => println!("view {}: changed on round trip", player.0),
        Err(error) => println!("view {} decode: {error:?}", player.0),
    }
    Ok(())
}
