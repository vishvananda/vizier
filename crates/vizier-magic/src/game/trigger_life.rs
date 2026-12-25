//! Ordered life changes performed by resolving spells and abilities.

use super::query::RulesQuery;

use vizier_core::PlayerId;

use super::EngineFault;
use crate::state::MagicEventKind;

pub(super) fn change<'a>(
    engine: impl Into<RulesQuery<'a>>,
    player: PlayerId,
    amount: i64,
) -> Result<Option<MagicEventKind>, EngineFault> {
    change_after(engine, std::iter::empty(), player, amount)
}

/// Each instruction keeps its own event, including a loss followed by a gain
/// to the same player. Later instructions start from the preceding planned
/// total in this game, so the reducer can apply them in order.
pub(super) fn change_after<'a, 'b>(
    engine: impl Into<RulesQuery<'a>>,
    prior: impl DoubleEndedIterator<Item = &'b MagicEventKind>,
    player: PlayerId,
    amount: i64,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let engine = engine.into();
    if amount == 0 {
        return Ok(None);
    }
    let before = life_before(engine, prior, player)?;
    if amount > 0 && !super::life_gain_prohibition::gain_allowed(engine, player)? {
        return Ok(None);
    }
    let amount = super::life_gain_increase::amount(engine, player, amount)?;
    let Some(after) = super::life_gain_prohibition::change(engine, player, before, amount)? else {
        return Ok(None);
    };
    Ok(Some(MagicEventKind::LifeChanged {
        game: engine.address().game,
        player,
        before,
        after,
    }))
}

fn life_before<'b>(
    query: RulesQuery<'_>,
    prior: impl DoubleEndedIterator<Item = &'b MagicEventKind>,
    player: PlayerId,
) -> Result<vizier_core::CheckedI64, EngineFault> {
    let before = query.player(player).ok_or(EngineFault::TriggerPlayer)?.life;
    Ok(prior
        .rev()
        .find_map(|event| match event {
            MagicEventKind::LifeChanged {
                game,
                player: changed_player,
                after,
                ..
            } if *game == query.address().game && *changed_player == player => Some(*after),
            _ => None,
        })
        .unwrap_or(before))
}

pub(super) fn exchange_after<'b>(
    query: RulesQuery<'_>,
    prior: impl DoubleEndedIterator<Item = &'b MagicEventKind> + Clone,
    [first, second]: [PlayerId; 2],
    maximum_difference: Option<u64>,
) -> Result<Option<[MagicEventKind; 2]>, EngineFault> {
    use vizier_engine::life_change::{LifeChangeError, exchange};

    // The announcement enforces any opponent restriction. An unrestricted
    // exchange can also involve teammates with individual totals.
    if first == second || !query.player_is_playing(first) || !query.player_is_playing(second) {
        return Ok(None);
    }
    let before_first = life_before(query, prior.clone(), first)?;
    let before_second = life_before(query, prior, second)?;
    // An exchange cannot happen partially: if either total would change but
    // that player cannot change life totals, neither player exchanges.
    // Nor does it happen where the player with the higher total cannot lose
    // life (rule 119.8).
    let higher = if before_first > before_second {
        first
    } else {
        second
    };
    if before_first != before_second
        && ([first, second].into_iter().any(|player| {
            super::rule_query_effect::player_has_rule(
                query,
                player,
                super::rule_query_effect::PLAYER_LIFE_TOTAL_LOCKED,
            )
        }) || super::life_gain_prohibition::loss_prohibited(query, higher)?)
    {
        return Ok(None);
    }
    if maximum_difference
        .is_some_and(|bound| before_first.get().abs_diff(before_second.get()) > bound)
    {
        return Ok(None);
    }
    let Some([first_delta, second_delta]) = exchange(
        &super::life_gain_prohibition::Hooks(query),
        [(&first, before_first.get()), (&second, before_second.get())],
    )
    .map_err(|error| match error {
        LifeChangeError::Hook(fault) => fault,
        LifeChangeError::Overflow => EngineFault::LifeOverflow,
    })?
    else {
        return Ok(None);
    };

    let event = |player, before: vizier_core::CheckedI64, delta| {
        let delta = super::life_gain_increase::amount(query, player, delta)?;
        let after = before
            .get()
            .checked_add(delta)
            .ok_or(EngineFault::LifeOverflow)?;
        Ok(MagicEventKind::LifeChanged {
            game: query.address().game,
            player,
            before,
            after: after.into(),
        })
    };
    Ok(Some([
        event(first, before_first, first_delta)?,
        event(second, before_second, second_delta)?,
    ]))
}

#[cfg(test)]
pub(in crate::game) mod tests {
    use super::*;
    use crate::CardPack;
    use crate::game::{ExecutionMode, MagicCommandMeta, MagicEngine, MagicOutcome};
    use crate::state::{RuleTag, RulesSource};
    use vizier_core::{ActorId, ClientCommandId, MatchId};

    fn engine() -> MagicEngine {
        let pack = CardPack::from_json_lines(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000009975","name":"Generic Life Sequence Fixture","layout":"normal","type_line":"Creature","oracle_text":"","power":"1","toughness":"1"}"#,
        )
        .expect("pack");
        let card = pack.id_for_name("Generic Life Sequence Fixture").unwrap();
        MagicEngine::new_with_opening_hands(
            MatchId(*b"life-changes-001"),
            [19; 32],
            pack,
            [(PlayerId(1), vec![card]), (PlayerId(2), vec![card])],
            1,
        )
        .expect("engine")
    }

    #[test]
    fn life_exchange_between_teammates_respects_individual_totals_and_limit() {
        use crate::state::{
            PlayerTopology, SeatId, TeamId, TeamTopology, TopologyDescriptor, ZoneKind,
        };
        use vizier_core::CheckedI64;
        let pack = engine().pack.clone();
        let topology = TopologyDescriptor {
            players: (0..4)
                .map(|index| PlayerTopology {
                    seat: SeatId(index),
                    player: PlayerId(index + 1),
                    starting_life: CheckedI64::new(if index == 2 { 15 } else { 20 }),
                })
                .collect(),
            teams: vec![
                TeamTopology {
                    team: TeamId(1),
                    members: vec![PlayerId(1), PlayerId(3)],
                    shared_life: None,
                },
                TeamTopology {
                    team: TeamId(2),
                    members: vec![PlayerId(2), PlayerId(4)],
                    shared_life: None,
                },
            ],
            active_player: PlayerId(1),
            enabled_shared_zones: [ZoneKind::Battlefield].into_iter().collect(),
        };
        let engine = MagicEngine::new_with_topology(
            MatchId(*b"life-team-test01"),
            [101; 32],
            pack,
            &topology,
            (1..=4).map(|id| (PlayerId(id), Vec::new())).collect(),
            0,
        )
        .unwrap();

        let pair = [PlayerId(1), PlayerId(3)];
        let query = engine.rules_query();
        assert!(!query.players_are_opponents(pair[0], pair[1]));
        let swap =
            |players, limit| exchange_after(query, std::iter::empty(), players, limit).unwrap();
        assert!(swap(pair, Some(4)).is_none());
        assert!(swap([pair[0], pair[0]], None).is_none());
        for limit in [None, Some(5)] {
            let events = swap(pair, limit).unwrap();
            let exchanged = events.map(|event| {
                let MagicEventKind::LifeChanged {
                    player,
                    before,
                    after,
                    ..
                } = event
                else {
                    panic!("expected a life change")
                };
                (player, before.get(), after.get())
            });
            assert_eq!(exchanged, [(pair[0], 20, 15), (pair[1], 15, 20)]);
        }
    }

    fn ordered_life_changes_preserve_events_and_replay() {
        let mut results = Vec::new();
        for mode in [ExecutionMode::Checked, ExecutionMode::Production] {
            let mut engine = engine();
            engine.set_execution_mode(mode);
            let initial = engine.state.clone();
            let mut events = Vec::new();
            for (player, amount) in [(PlayerId(1), -3), (PlayerId(2), 2), (PlayerId(1), 3)] {
                crate::game::trigger_effect::push_life_change(
                    engine.rules_query(),
                    &mut events,
                    player,
                    amount,
                )
                .unwrap();
            }
            let changes: Vec<_> = events
                .iter()
                .map(|event| match event {
                    MagicEventKind::LifeChanged {
                        player,
                        before,
                        after,
                        ..
                    } => (*player, before.get(), after.get()),
                    _ => panic!("expected a life-change event"),
                })
                .collect();
            assert_eq!(
                changes,
                [
                    (PlayerId(1), 20, 17),
                    (PlayerId(2), 20, 22),
                    (PlayerId(1), 17, 20)
                ]
            );
            let meta = MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(1),
                actor: ActorId(101),
                player: PlayerId(1),
                base_revision: engine.state.revision,
                origin: crate::CommandOrigin::Player,
            };
            assert!(matches!(
                engine.commit(meta, RulesSource::Rule(RuleTag(998)), events),
                MagicOutcome::Committed(_)
            ));
            let replay = MagicEngine::production_replay(initial, engine.batches()).unwrap();
            assert_eq!(replay, engine.state);
            assert_eq!(replay.canonical_hash(), engine.state.canonical_hash());
            results.push((engine.state.clone(), engine.batches().to_vec()));
        }
        assert_eq!(results[0], results[1]);
    }

    fn ordered_life_changes_check_pending_overflow_and_absent_players() {
        let engine = engine();
        let query = engine.rules_query();
        let player = PlayerId(1);
        let pending = [MagicEventKind::LifeChanged {
            game: query.address().game,
            player,
            before: 20.into(),
            after: i64::MAX.into(),
        }];
        assert_eq!(
            change_after(query, pending.iter(), player, 1),
            Err(EngineFault::LifeOverflow)
        );
        assert_eq!(
            change_after(query, pending.iter(), PlayerId(99), 1),
            Err(EngineFault::TriggerPlayer)
        );
        assert_eq!(
            change_after(query, pending.iter(), PlayerId(99), 0),
            Ok(None)
        );
        assert_eq!(
            crate::game::effect_creation::life_change_after(query, PlayerId(99), 1, pending.iter()),
            Ok(None)
        );
    }

    #[test]
    fn captured_life_lock_preserves_totals_and_rejects_partial_exchange() {
        use crate::game::rule_query_effect::{QueryEffectRequest, Subject, create};
        use crate::state::ObjectReference;
        use vizier_rules::{CapturedRuleKind, DurationKind};

        let mut engine = engine();
        let initial = engine.state.clone();
        let source = ObjectReference::Live(engine.state.objects().iter().next().unwrap().0);
        let id = engine.state.effects().next_ids(1).unwrap()[0];
        let MagicEventKind::EffectCreated(mut effect) = create(
            &engine,
            QueryEffectRequest {
                id,
                source: &source,
                controller: PlayerId(1),
                program: vizier_content_magic::ProgramId::from_index(0),
                subject: Subject::Player(PlayerId(1)),
                duration: DurationKind::Permanent,
                rule: CapturedRuleKind::PlayerLifeTotalLocked,
            },
        )
        .unwrap()
        .unwrap() else {
            panic!("expected captured life lock");
        };
        effect.source = RulesSource::Rule(RuleTag(998));
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(1),
            actor: ActorId(101),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::Player,
        };
        assert!(matches!(
            engine.commit(
                meta,
                RulesSource::Rule(RuleTag(998)),
                vec![MagicEventKind::EffectCreated(effect)]
            ),
            MagicOutcome::Committed(_)
        ));
        let query = engine.rules_query();
        assert_eq!(change(query, PlayerId(1), 3), Ok(None));
        assert_eq!(change(query, PlayerId(1), -3), Ok(None));
        assert!(change(query, PlayerId(2), -3).unwrap().is_some());
        assert!(!crate::game::life_paid_mana::can_pay_life(
            query,
            PlayerId(1),
            1
        ));
        assert!(crate::game::life_paid_mana::can_pay_life(
            query,
            PlayerId(1),
            0
        ));
        let prior = [MagicEventKind::LifeChanged {
            game: query.address().game,
            player: PlayerId(2),
            before: 20.into(),
            after: 17.into(),
        }];
        assert_eq!(
            exchange_after(query, prior.iter(), [PlayerId(1), PlayerId(2)], None),
            Ok(None)
        );
        assert_eq!(
            MagicEngine::production_replay(initial, engine.batches()).unwrap(),
            engine.state
        );
    }

    pub(in crate::game) fn assert_ordered_life_changes() {
        ordered_life_changes_preserve_events_and_replay();
        ordered_life_changes_check_pending_overflow_and_absent_players();
    }
}
