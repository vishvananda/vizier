//! Foretell's hand-to-exile special action and later-turn cast permission.

use vizier_content_magic::{AbilityDefinition, CostExprId};
use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::command::{BoundaryPlan, faulted, rejected};
use super::mana::spend_mana;
use super::{
    AbilityActivation, CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
};
use crate::state::{
    MagicEventKind, ManaRequirement, ObjectRole, RegionPlacement, RuleTag, RulesSource,
    ZoneChangeRequest, ZoneKind,
};

/// A face-down exiled card foretold by its owner (CR 702.143).
pub(super) const FORETELL_FACE_DOWN: RuleTag = RuleTag(70_143);
/// An instruction defined the foretell cost as the card's mana cost less
/// two generic mana. The cause and timing are public, the card is private.
pub(super) const FORETOLD_LESS_TWO: RuleTag = RuleTag(70_562);

pub(super) fn foretold(rule: Option<RuleTag>) -> bool {
    matches!(rule, Some(FORETELL_FACE_DOWN | FORETOLD_LESS_TWO))
}

pub(super) const FORETELL_CAST: RuleTag = RuleTag(701_431);

pub(super) fn ability(engine: &MagicEngine, object: ObjectId) -> Option<&AbilityDefinition> {
    let definition = engine.card_definition(object)?;
    let mechanic = engine
        .pack
        .catalog()
        .registries
        .mechanics
        .id_for("foretell")?;
    engine
        .pack
        .abilities(definition)
        .into_iter()
        .find(|ability| ability.mechanic == mechanic)
}

pub(super) fn is_action(engine: &MagicEngine, activation: AbilityActivation) -> bool {
    ability(engine, activation.source)
        .is_some_and(|ability| ability.ordinal == activation.ability_ordinal)
}

pub(super) fn during_own_turn(engine: &MagicEngine, player: PlayerId) -> bool {
    engine.active_flow().turn.player.active() == Some(player)
}

pub(super) fn can_cast(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    let Some(state) = engine.state.active_object(object) else {
        return false;
    };
    state.location == engine.location(ZoneKind::Exile, None)
        && engine.owner(object) == Some(player)
        && state.created_at < engine.active_flow().turn.started_at
        && state.representation.card_like().is_some_and(|card| {
            card.face.face_down == Some(FORETOLD_LESS_TWO) && card.card_definition().is_some()
                || card.face.face_down == Some(FORETELL_FACE_DOWN)
                    && ability(engine, object).is_some()
        })
}

pub(super) fn cost_id(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> Option<CostExprId> {
    let profile = engine
        .state
        .active_object(object)?
        .representation
        .card_like()?
        .face
        .face_down;
    (profile == Some(FORETELL_FACE_DOWN) && can_cast(engine, object, player))
        .then(|| ability(engine, object))
        .flatten()?
        .activation
        .as_ref()?
        .mana_cost
}

pub(super) fn execute(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
) -> MagicOutcome {
    if engine.priority_holder() != Some(meta.player) {
        return rejected(CommandRejection::NoPriority);
    }
    if !engine.object_in_player_region(object, ZoneKind::Hand, meta.player) {
        return rejected(CommandRejection::NotInHand);
    }
    if ability(engine, object).is_none() {
        return rejected(CommandRejection::UnknownAbility);
    }
    if !during_own_turn(engine, meta.player) {
        return rejected(CommandRejection::CastTimingRestriction);
    }
    let before_mana = engine
        .player(meta.player)
        .expect("priority player")
        .mana
        .clone();
    let requirements = [ManaRequirement::Generic(CheckedI64::new(2))];
    let Some(payment) = spend_mana(
        &before_mana,
        &requirements,
        &super::mana::ManaSpendKind::Foretell,
        &engine.mana_spend_permissions(meta.player),
        engine.unlimited_mana_for(meta.player),
    ) else {
        return rejected(CommandRejection::CannotPay);
    };
    let request = ZoneChangeRequest::move_to(
        object,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Exile, None),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    )
    .with_face_down(Some(FORETELL_FACE_DOWN));
    let mut plan = BoundaryPlan {
        before: vec![MagicEventKind::ManaChanged {
            game: engine.state.active_game_id(),
            player: meta.player,
            before: before_mana,
            after: payment.remaining,
        }],
        ..Default::default()
    };
    let Some(generation) = object.generation.checked_add(1) else {
        return faulted(EngineFault::EffectIdentity);
    };
    let successor = ObjectId::from_parts(object.slot, generation);
    match super::knowledge::moved_object_mutation(
        engine.rules_query(),
        &RulesSource::Rule(FORETELL_FACE_DOWN),
        meta.player,
        &request,
        successor,
    ) {
        Ok(Some(event)) => plan.after.push(event),
        Ok(None) => {}
        Err(error) => return faulted(error),
    }
    plan.zone_change_batches.push(vec![request]);
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Rule(FORETELL_FACE_DOWN),
        plan,
        engine.priority_starter(),
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::CardPack;
    use crate::game::MagicCommand;
    use crate::game::test_support::{Driver, object_in};
    use vizier_core::MatchId;

    const FORETELLER: &str = "00000000-0000-4000-8000-000000007143";
    const PLAIN: &str = "00000000-0000-4000-8000-000000007144";
    const CARDS: &str = concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000007143","name":"Generic Foreteller","layout":"normal","mana_cost":"{4}","type_line":"Creature — Bird","oracle_text":"Foretell {0}","power":"2","toughness":"2","keywords":["Foretell"]}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000007144","name":"Ordinary Bird","layout":"normal","mana_cost":"{4}","type_line":"Creature — Bird","oracle_text":"","power":"2","toughness":"2","keywords":[]}"#,
    );

    pub(crate) fn foretell_permission_starts_on_later_turn_and_uses_printed_cost() {
        let pack = CardPack::from_json_lines(CARDS).expect("generic cards");
        let foretell = pack.id_for_oracle(FORETELLER).expect("foretell");
        let plain = pack.id_for_oracle(PLAIN).expect("plain");
        let a = PlayerId(1);
        let b = PlayerId(2);
        let mut engine = MagicEngine::new_with_opening_hands(
            MatchId(*b"foretell-test-01"),
            [41; 32],
            pack,
            [(a, vec![foretell; 12]), (b, vec![plain; 12])],
            2,
        )
        .expect("game");
        let game = engine.state.root_game;
        engine
            .state
            .instances
            .get_mut(game)
            .expect("game")
            .players
            .get_mut(&a)
            .expect("player")
            .unlimited_mana = true;
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        let object = object_in(&engine, Some(a), ZoneKind::Hand, FORETELLER);
        let printed = ability(&engine, object).expect("foretell ability");
        let ordinal = printed.ordinal;
        assert!(is_action(
            &engine,
            AbilityActivation {
                source: object,
                ability_ordinal: ordinal,
            }
        ));
        driver.commit(
            &mut engine,
            a,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source: object,
                    ability_ordinal: ordinal,
                },
            },
        );
        let exiled = object_in(&engine, None, ZoneKind::Exile, FORETELLER);
        assert!(!can_cast(&engine, exiled, a));
        assert!(!can_cast(&engine, exiled, b));
        let exile_region = engine.location(ZoneKind::Exile, None).region;
        assert!(
            engine
                .visible_region_objects(exile_region, a)
                .contains(&exiled)
        );
        assert!(
            !engine
                .visible_region_objects(exile_region, b)
                .contains(&exiled)
        );
        driver.finish_turn(&mut engine);
        driver.finish_turn(&mut engine);
        driver.enter_main(&mut engine);
        assert!(can_cast(&engine, exiled, a));
        let cost = cost_id(&engine, exiled, a).expect("foretell cost");
        assert_eq!(
            engine
                .pack
                .locked_cost_options(cost, &BTreeMap::default(), false),
            Some(vec![Vec::new()])
        );
        driver.commit(&mut engine, a, MagicCommand::CastSpell { object: exiled });
        let spell = object_in(&engine, None, ZoneKind::Stack, FORETELLER);
        let state = engine.state.active_object(spell).expect("spell");
        assert_eq!(
            state
                .representation
                .card_like()
                .expect("card")
                .face
                .face_down,
            None
        );
    }

    #[test]
    fn concurrent_foretell_actions_pay_separately_and_permissions_follow_incarnations() {
        use crate::game::test_support::move_to_zone;
        use crate::state::{ManaExpiry, ManaKind, ManaRestrictionId, ManaUnit, ObjectReference};
        use vizier_core::EventSeq;

        let pack = CardPack::from_json_lines(CARDS).expect("cards");
        let foretell = pack.id_for_oracle(FORETELLER).expect("foretell");
        let plain = pack.id_for_oracle(PLAIN).expect("plain");
        let a = PlayerId(1);
        let b = PlayerId(2);
        let mut engine = MagicEngine::new_with_opening_hands(
            MatchId(*b"foretell-test-02"),
            [42; 32],
            pack,
            [(a, vec![foretell; 12]), (b, vec![plain; 12])],
            3,
        )
        .expect("game");
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        let objects = engine.objects_in(engine.location(ZoneKind::Hand, Some(a)));
        let first = objects[0];
        let second = objects[1];
        let third = objects[2];
        let ordinal = ability(&engine, first).expect("ability").ordinal;
        let creature = engine
            .pack
            .catalog()
            .registries
            .card_types
            .id_for("Creature")
            .expect("creature");
        let restriction = ManaRestrictionId::from_definition(
            vizier_content_magic::ManaSpendRestrictionDefinition::activate_permanent_card_type(
                creature,
            ),
        )
        .expect("restriction");
        let restricted = ManaUnit {
            kind: ManaKind::Colorless,
            amount: 2_i64.into(),
            source: ObjectReference::Live(first),
            produced_by: EventSeq(1),
            restrictions: vec![restriction],
            riders: Vec::new(),
            snow: false,
            cast_only: None,
            expires: ManaExpiry::Step,
        };
        let game = engine.state.root_game;
        engine
            .state
            .instances
            .get_mut(game)
            .expect("game")
            .players
            .get_mut(&a)
            .expect("player")
            .mana = vec![restricted.clone()];
        let command = |source| MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: ordinal,
            },
        };
        driver.rejected(&mut engine, a, command(first), CommandRejection::CannotPay);
        let mut unrestricted = restricted.clone();
        unrestricted.restrictions.clear();
        unrestricted.amount = 4_i64.into();
        engine
            .state
            .instances
            .get_mut(game)
            .expect("game")
            .players
            .get_mut(&a)
            .expect("player")
            .mana
            .push(unrestricted);
        driver.commit(&mut engine, a, command(first));
        let first_exile = object_in(&engine, None, ZoneKind::Exile, FORETELLER);
        let remaining = &engine.player(a).expect("player").mana;
        assert_eq!(
            remaining.iter().map(|unit| unit.amount.get()).sum::<i64>(),
            4
        );
        assert!(
            remaining
                .iter()
                .any(|unit| unit.restrictions == vec![restriction])
        );
        driver.commit(&mut engine, a, command(second));
        let remainder = &engine.player(a).expect("player").mana;
        assert_eq!(remainder.len(), 1);
        assert_eq!(remainder[0].amount.get(), 2);
        assert_eq!(remainder[0].restrictions, vec![restriction]);
        assert!(matches!(remainder[0].source, ObjectReference::LastKnown(_)));
        driver.rejected(&mut engine, a, command(third), CommandRejection::CannotPay);
        let exiled = engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .to_vec();
        assert_eq!(exiled.len(), 2);
        assert!(exiled.iter().all(|object| !can_cast(&engine, *object, a)));
        driver.finish_turn(&mut engine);
        driver.finish_turn(&mut engine);
        driver.enter_main(&mut engine);
        assert!(exiled.iter().all(|object| can_cast(&engine, *object, a)));
        assert!(!can_cast(&engine, first, a));
        assert!(!can_cast(&engine, second, a));
        move_to_zone(
            &mut engine,
            first_exile,
            ZoneKind::Hand,
            Some(a),
            ObjectRole::ZoneCard,
            900,
        );
        let returned = ObjectId::from_parts(first_exile.slot, first_exile.generation + 1);
        move_to_zone(
            &mut engine,
            returned,
            ZoneKind::Exile,
            None,
            ObjectRole::ZoneCard,
            901,
        );
        let new_exile = ObjectId::from_parts(returned.slot, returned.generation + 1);
        assert!(!can_cast(&engine, first_exile, a));
        assert!(!can_cast(&engine, new_exile, a));
        assert!(can_cast(
            &engine,
            *exiled
                .iter()
                .find(|object| **object != first_exile)
                .expect("other"),
            a
        ));
    }
}
