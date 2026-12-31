//! Per-source combat hits are separate trigger observations, even in one batch.
use super::{EngineFault, query::RulesQuery};
use crate::state::{
    CurrentCharacteristics, DamageEvent, DamageRecipient, GameInt, ObjectReference,
};
use vizier_core::PlayerId;

/// Read the characteristics captured for the damage source, including LKI when
/// the source has since departed. Missing LKI is not a matching source.
pub(super) fn source_characteristics(
    query: RulesQuery<'_>,
    source: &ObjectReference,
) -> Result<Option<CurrentCharacteristics>, EngineFault> {
    match source {
        ObjectReference::Live(id) => query
            .current_characteristics(*id)
            .map(Some)
            .map_err(|_| EngineFault::Characteristics),
        ObjectReference::LastKnown(id) => Ok(query
            .last_known(*id)
            .map(|known| (*known.characteristics).clone())),
    }
}

/// Match the creature's current or last-known controller and full type
/// line, including characteristic-defining changeling types.
pub(super) fn controlled_creature(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    controller: PlayerId,
    subtype: Option<vizier_content_magic::SubtypeId>,
) -> Result<bool, EngineFault> {
    let Some(creature) = query.pack.creature_type() else {
        return Ok(false);
    };
    Ok(
        source_characteristics(query, source)?.is_some_and(|current| {
            current.controller == Some(controller)
                && current.type_line.card_types.contains(&creature)
                && subtype.is_none_or(|id| current.type_line.subtypes.contains(&id))
        }),
    )
}

/// Preserve the damage actually dealt for each qualifying source and player.
/// Two creatures hitting the same player have separate amounts (CR 603.2c).
/// The caller owns the source's controller/type predicate and recipient scope.
pub(super) fn collect<E>(
    damage: &DamageEvent,
    mut source_matches: impl FnMut(&ObjectReference) -> Result<bool, E>,
    mut recipient_matches: impl FnMut(&DamageRecipient) -> bool,
) -> Result<Vec<(&ObjectReference, PlayerId, GameInt)>, E> {
    let mut hits = Vec::new();
    for assignment in &damage.assignments {
        if !assignment.combat || !source_matches(&assignment.source)? {
            continue;
        }
        for recipient in &assignment.recipients {
            if let DamageRecipient::Player { player, amount, .. } = recipient
                && *amount > GameInt::ZERO
                && recipient_matches(recipient)
            {
                hits.push((&assignment.source, *player, *amount));
            }
        }
    }
    Ok(hits)
}

/// One trigger per matching creature-to-player combat hit. The effect's source
/// and controller stay those of the watching ability, not the damaging creature.
pub(super) fn collect_creatures(
    input: super::token_damage_trigger::Input<'_, '_>,
    subtype: Option<vizier_content_magic::SubtypeId>,
) -> Result<(), EngineFault> {
    let super::token_damage_trigger::Input {
        query,
        damage,
        excess: _,
        caused_by,
        source,
        controller,
        ability,
        output,
    } = input;
    let watcher = (ObjectReference::Live(source), controller, ability);
    creature_hits(query, (damage, caused_by), watcher, subtype, output)
}

/// The hits of one watcher. The source of a created watcher may have left.
pub(super) fn creature_hits(
    query: RulesQuery<'_>,
    (damage, caused_by): (&DamageEvent, vizier_core::EventSeq),
    (source, controller, ability): (
        ObjectReference,
        PlayerId,
        &vizier_content_magic::AbilityDefinition,
    ),
    subtype: Option<vizier_content_magic::SubtypeId>,
    output: &mut Vec<super::triggers::ObservedTrigger>,
) -> Result<(), EngineFault> {
    let hits = collect(
        damage,
        |reference| controlled_creature(query, reference, controller, subtype),
        |recipient| super::damage_triggers::recipient_in_game(query, recipient),
    )?;
    if hits.is_empty() {
        return Ok(());
    }
    let needs_amount = super::damage_triggers::captures_event_amount(query.pack.catalog(), ability);
    let needs_dealer =
        super::trigger_capture_schema::captures_combat_dealer(ability, query.pack.catalog());
    for (dealer, player, amount) in hits {
        use crate::state::TypedValue::{Integer, Object, Player};
        let subject = if needs_dealer {
            Object(dealer.clone())
        } else {
            Player(player)
        };
        let captured = if needs_amount {
            vec![subject, Integer(amount)]
        } else {
            vec![subject]
        };
        output.push(super::triggers::ObservedTrigger {
            address: query.address(),
            ability: ability.clone(),
            source: source.clone(),
            controller,
            caused_by,
            captured,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{collect, controlled_creature};
    use crate::game::test_support::{BEARS, CARDS, setup_two_creatures};
    use crate::state::{DamageEvent, DamageRecipient, DamageSourceAssignment, ObjectReference};
    use vizier_core::{MatchId, PlayerId};

    #[test]
    fn subtype_filter_uses_the_damage_sources_controller() {
        let (engine, _, _, first, second) =
            setup_two_creatures(MatchId(*b"subtype-hit-test"), CARDS, BEARS, BEARS);
        let subtype = engine
            .pack
            .catalog()
            .registries
            .subtypes
            .id_for("Bear")
            .unwrap();
        assert!(
            controlled_creature(
                engine.rules_query(),
                &ObjectReference::Live(first),
                PlayerId(1),
                Some(subtype)
            )
            .unwrap()
        );
        assert!(
            !controlled_creature(
                engine.rules_query(),
                &ObjectReference::Live(second),
                PlayerId(1),
                Some(subtype)
            )
            .unwrap()
        );
    }

    #[test]
    fn subtype_collector_emits_one_observation_per_controlled_hit() {
        use crate::game::test_support::setup_battlefield;
        use crate::game::token_damage_trigger::Input;
        use crate::state::TypedValue;

        let (engine, _, _, controlled, opposing) = setup_battlefield(
            MatchId(*b"subtype-hits-001"),
            CARDS,
            &[BEARS, BEARS],
            &[BEARS],
        );
        let subtype = engine
            .pack
            .catalog()
            .registries
            .subtypes
            .id_for("Bear")
            .unwrap();
        let ability = engine.pack.catalog().abilities.iter().next().unwrap();
        let assignment = |source, combat, recipient| DamageSourceAssignment {
            source: ObjectReference::Live(source),
            combat,
            deathtouch: false,
            infect: None,
            recipients: vec![recipient],
            exceptions: crate::state::DamageExceptions::default(),
        };
        let player = DamageRecipient::Player {
            game: engine.state.active_game_id(),
            player: PlayerId(2),
            amount: 1.into(),
        };
        let damage = DamageEvent {
            results: Vec::new(),
            assignments: vec![
                assignment(controlled[0], true, player),
                assignment(controlled[1], true, player),
                assignment(opposing[0], true, player),
                assignment(controlled[0], false, player),
                assignment(
                    controlled[0],
                    true,
                    DamageRecipient::Object {
                        object: opposing[0],
                        amount: 1.into(),
                    },
                ),
            ],
            prevention: Vec::new(),
        };
        let mut output = Vec::new();
        super::collect_creatures(
            Input {
                query: engine.rules_query(),
                damage: &damage,
                excess: &std::collections::BTreeMap::default(),
                caused_by: engine.state.next_event,
                source: controlled[0],
                controller: PlayerId(1),
                ability,
                output: &mut output,
            },
            Some(subtype),
        )
        .unwrap();
        assert_eq!(output.len(), 2);
        assert!(
            output
                .iter()
                .all(|trigger| trigger.captured == [TypedValue::Player(PlayerId(2))])
        );
    }

    #[test]
    fn per_source_hits_keep_multiplicity_and_exclude_other_damage() {
        let (engine, _, _, first, second) =
            setup_two_creatures(MatchId(*b"combat-hit-test1"), CARDS, BEARS, BEARS);
        let player = |amount: i64| DamageRecipient::Player {
            game: engine.state.active_game_id(),
            player: PlayerId(2),
            amount: amount.into(),
        };
        let assignment = |source, combat, recipients| DamageSourceAssignment {
            source: ObjectReference::Live(source),
            combat,
            deathtouch: false,
            infect: None,
            recipients,
            exceptions: crate::state::DamageExceptions::default(),
        };
        let damage = DamageEvent {
            results: Vec::new(),
            assignments: vec![
                assignment(first, true, vec![player(1)]),
                assignment(second, true, vec![player(2)]),
                assignment(first, false, vec![player(4)]),
                assignment(first, true, vec![player(0)]),
                assignment(
                    first,
                    true,
                    vec![DamageRecipient::Object {
                        object: second,
                        amount: 3.into(),
                    }],
                ),
            ],
            prevention: Vec::new(),
        };
        let all = collect(&damage, |_| Ok::<_, ()>(true), |_| true).unwrap();
        assert_eq!(
            all,
            [
                (&ObjectReference::Live(first), PlayerId(2), 1.into()),
                (&ObjectReference::Live(second), PlayerId(2), 2.into())
            ]
        );
        let one = collect(
            &damage,
            |source| Ok::<_, ()>(source == &ObjectReference::Live(first)),
            |_| true,
        )
        .unwrap();
        assert_eq!(
            one,
            [(&ObjectReference::Live(first), PlayerId(2), 1.into())]
        );
        assert!(
            collect(&damage, |_| Ok::<_, ()>(true), |_| false)
                .unwrap()
                .is_empty()
        );
    }
}
