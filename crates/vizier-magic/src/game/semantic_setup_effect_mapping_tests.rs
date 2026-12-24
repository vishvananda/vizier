//! Fresh local construction through the shared effect mapper; permission/export
//! policy and a complete independently sampled root remain separate obligations.
use super::*;
use crate::state::{EffectKind, RulesSource, TurnIdRef};

fn rebind(
    effect: &EffectState,
    old_target: ObjectId,
    target: ObjectId,
    setup: &SemanticSetup,
    bindings: &[(EffectId, EffectId)],
) -> EffectState {
    let engine = setup.engine();
    let object = |reference: &ObjectReference| {
        if reference == &ObjectReference::Live(old_target) {
            Ok(ObjectReference::Live(target))
        } else {
            Err(())
        }
    };
    let dependency = |id: &EffectId| {
        bindings
            .iter()
            .find(|(old, _)| old == id)
            .map(|(_, local)| *local)
            .ok_or(())
    };
    let timestamp = |time: &Timestamp| Ok::<_, ()>(Timestamp(time.0 + 1));
    let kind = effect
        .kind
        .try_map_references(object, timestamp, dependency, |_| {
            Err::<vizier_core::EventSeq, _>(())
        })
        .unwrap();
    let duration = effect
        .duration
        .try_map_references(
            object,
            timestamp,
            |_| Err::<vizier_core::EventSeq, _>(()),
            |game, flow, _| {
                assert_eq!(*game, effect.game);
                assert_eq!(Some(*flow), effect.flow);
                Ok(TurnIdRef {
                    game: engine.state.active_game_id(),
                    flow: engine.active_flow_id(),
                    turn: engine.active_flow().turn.turn,
                })
            },
        )
        .unwrap();
    effect
        .try_map_parts(
            |id, _, flow| {
                Ok((
                    dependency(id)?,
                    engine.state.active_game_id(),
                    flow.map(|_| engine.active_flow_id()),
                ))
            },
            |source| match source {
                RulesSource::Object(reference) => object(reference).map(RulesSource::Object),
                _ => Err(()),
            },
            timestamp,
            |_| Ok(duration.clone()),
            |_| Ok(kind.clone()),
            |value| {
                value.try_map_references(object, |_| Err::<crate::state::CardComponentId, _>(()))
            },
        )
        .unwrap()
}

#[test]
fn shared_effect_mapping_rebuilds_fresh_damaged_creature_without_replaying_spells() {
    let mut source = SemanticSetup::new(fresh()).unwrap();
    let old_target = place(&mut source, 971, 2);
    let old_ids = source.engine().state.effects().next_ids(2).unwrap();
    let older = scalar(&source, old_ids[0], old_target, 3, Timestamp(1));
    let mut newer = scalar(&source, old_ids[1], old_target, 5, Timestamp(2));
    let EffectKind::Continuous(parts) = &mut newer.kind else {
        panic!("continuous");
    };
    parts.parts[0].depends_on.push(older.id);
    source
        .stage(vec![
            MagicEventKind::EffectCreated(Box::new(older.clone())),
            MagicEventKind::EffectCreated(Box::new(newer.clone())),
        ])
        .unwrap();
    let original = source.finish().unwrap();
    let before = original.serialization_record();

    let mut local = SemanticSetup::new(fresh()).unwrap();
    // Move local inventory through an independent incarnation before placement.
    let location = local
        .engine()
        .location(ZoneKind::Library, Some(PlayerId(1)));
    let object = local.engine().objects_in(location)[0];
    let batch = local
        .engine()
        .zone_batch(&[ZoneChangeRequest::move_to(
            object,
            local.engine().state.active_game_id(),
            location,
            RegionPlacement::Bottom,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    local
        .stage(vec![MagicEventKind::ZoneChanged(batch)])
        .unwrap();
    let target = place(&mut local, 971, 2);
    assert_ne!(target, old_target);
    let temporary_id = local.engine().state.effects().next_ids(1).unwrap()[0];
    let temporary = scalar(&local, temporary_id, target, 7, Timestamp(1));
    local
        .stage(vec![MagicEventKind::EffectCreated(Box::new(
            temporary.clone(),
        ))])
        .unwrap();
    local
        .stage(vec![MagicEventKind::EffectRemoved {
            effect: temporary_id,
            before: Box::new(temporary),
        }])
        .unwrap();
    let local_ids = local.engine().state.effects().next_ids(2).unwrap();
    let bindings = [(old_ids[0], local_ids[1]), (old_ids[1], local_ids[0])];
    let mapped_old = rebind(&older, old_target, target, &local, &bindings);
    let mapped_new = rebind(&newer, old_target, target, &local, &bindings);
    // Reverse installation order; retained dependency/timestamp order must win.
    local
        .stage(vec![
            MagicEventKind::EffectCreated(Box::new(mapped_new.clone())),
            MagicEventKind::EffectCreated(Box::new(mapped_old.clone())),
        ])
        .unwrap();
    let local = local.finish().unwrap();
    assert_eq!(power(&original, old_target), (Some(5), Some(5)));
    assert_eq!(power(&local, target), power(&original, old_target));
    for (mut engine, object, old, new) in [
        (original.clone(), old_target, older, newer),
        (local, target, mapped_old, mapped_new),
    ] {
        assert_eq!(engine.project(PlayerId(1)).battlefield[0].damage, 2);
        knowledge::commit(
            &mut engine,
            MagicEventKind::EffectRemoved {
                effect: new.id,
                before: Box::new(new),
            },
        );
        assert_eq!(power(&engine, object), (Some(3), Some(3)));
        knowledge::commit(
            &mut engine,
            MagicEventKind::EffectRemoved {
                effect: old.id,
                before: Box::new(old),
            },
        );
        // Ordinary commit runs state-based actions immediately after removal.
        assert!(engine.rules_query().object(object).is_none());
        let (player, command) = crate::game::test_support::empty_board_command(&engine);
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(90_000),
            actor: ActorId(u64::from(player.0)),
            player,
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        };
        assert!(matches!(
            engine.submit(meta, command),
            MagicOutcome::Committed(_)
        ));
        assert!(engine.rules_query().object(object).is_none());
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
                .len(),
            1
        );
    }
    assert_eq!(original.serialization_record(), before);
}
