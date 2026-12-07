use super::*;
use crate::game::test_support::{Driver, recipient_truth};
use crate::state::{
    ManaExpiry, ManaKind, ManaRequirement, ManaRestrictionId, ManaUnit, ObjectReference, ZoneKind,
};
use crate::{
    CardPack, MagicCommand, ManaAbilityActivation, PinnedMatchDecks, PinnedMatchScenario,
    VisibleActionKind,
};
use vizier_core::{EventSeq, Hash256, MatchId, ObjectId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

pub(crate) fn contract() {
    let source = [
        include_str!("../../../../fixtures/cards/registered-companion.jsonl"),
        include_str!("../../../../fixtures/cards/companion-jegantha.jsonl"),
    ]
    .concat();
    let pack = CardPack::from_json_lines(&source).expect("typed companion catalog");
    for (index, condition) in vizier_content_magic::CompanionCondition::PRINTED
        .iter()
        .enumerate()
    {
        let definition = pack
            .id_for_name(&format!("Generic Companion {}", index + 1))
            .unwrap();
        let ability = pack.abilities(definition)[0];
        assert_eq!(
            vizier_content_magic::decode_companion(
                pack.catalog()
                    .program(ability.primary_program().unwrap())
                    .unwrap()
            ),
            Some(*condition)
        );
        let rendered = vizier_content_magic::RulesTextRenderer::new(
            pack.catalog(),
            vizier_content_magic::ReminderPolicy::None,
        )
        .render_card(definition);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(pack.catalog()).unwrap(),
            format!("Companion — {}", condition.rules_text())
        );
        let (tag, operand) = condition.encoding();
        assert_eq!(
            vizier_content_magic::CompanionCondition::from_encoding(tag, operand),
            Some(*condition)
        );
    }
    assert_eq!(
        vizier_content_magic::CompanionCondition::from_encoding(255, 0),
        None
    );
    native_action_and_recipient_roots(pack);
    restricted_mana();
}

fn native_action_and_recipient_roots(pack: CardPack) {
    let land = pack.id_for_name("Generic Companion Payment Land").unwrap();
    let subject = pack.id_for_name("Jegantha, the Wellspring").unwrap();
    let decks = PinnedMatchDecks {
        main: [(A, vec![land; 8]), (B, vec![land; 8])],
        sideboards: [(A, vec![subject]), (B, vec![land])],
    };
    let scenario = PinnedMatchScenario {
        opening_ante: None,
        opening_hand: 1,
        starting_life: [20; 2],
        ante: false,
        opening_permanents: vec![],
    };
    let selection = CompanionSelection {
        choices: vec![(A, 0)],
        minimum_deck_size: 0,
    };
    let mut engine = MagicEngine::new_shuffled_pinned_companion_scenario(
        MatchId([229; 16]),
        [29; 32],
        pack.clone(),
        decks.clone(),
        &scenario,
        &selection,
        Hash256([0; 32]),
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.next_command = 2;
    driver.checkpoint(&engine);
    driver.commit(&mut engine, A, MagicCommand::KeepOpeningHand);
    driver.commit(&mut engine, B, MagicCommand::KeepOpeningHand);
    for _ in 0..8 {
        if engine.active_flow().turn.phase == PhaseKind::PrecombatMain {
            break;
        }
        driver.pass_holder(&mut engine);
    }
    assert_eq!(engine.active_flow().turn.phase, PhaseKind::PrecombatMain);
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(A)))[0];
    driver.commit(&mut engine, A, MagicCommand::PlayLand { object: hand });
    let source = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let ability_ordinal = pack.mana_ability_definitions(land)[0].ordinal;
    driver.commit(
        &mut engine,
        A,
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source,
                ability_ordinal,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    for viewer in [A, B] {
        let graph = engine
            .semantic_reference_graph(viewer)
            .expect("companion is public to both recipients");
        let mut hypothesis = recipient_truth(&engine, &graph);
        for player in [A, B] {
            hypothesis.outside_game.insert(
                player,
                engine
                    .player(player)
                    .unwrap()
                    .outside_game
                    .iter()
                    .map(|component| engine.component_definition(*component).unwrap())
                    .collect(),
            );
        }
        let (root, _) = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([230; 16]),
            [30; 32],
            pack.clone(),
            &graph,
            &hypothesis,
        )
        .unwrap();
        assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
    }
    let effect = engine
        .project(A)
        .actions
        .iter()
        .find(|offer| offer.kind == VisibleActionKind::TakeSpecialAction)
        .unwrap()
        .effect
        .unwrap();
    driver.checkpoint(&engine);
    driver.commit(&mut engine, A, MagicCommand::TakeSpecialAction { effect });
    assert!(engine.state.effects().get(effect).is_none());
    assert!(engine.stack_objects().is_empty());
    assert_eq!(
        engine
            .player(A)
            .unwrap()
            .mana
            .iter()
            .map(|unit| unit.amount.get())
            .sum::<i64>(),
        0
    );
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(A)))
            .iter()
            .any(|id| engine.card_definition(*id) == Some(subject))
    );
    assert!(
        !engine
            .project(A)
            .actions
            .iter()
            .any(|offer| offer.kind == VisibleActionKind::TakeSpecialAction)
    );
    let duplicate = CompanionSelection {
        choices: vec![(A, 0), (A, 0)],
        minimum_deck_size: 0,
    };
    assert!(matches!(
        MagicEngine::new_shuffled_pinned_companion_scenario(
            MatchId([231; 16]),
            [31; 32],
            pack,
            decks,
            &scenario,
            &duplicate,
            Hash256([0; 32])
        ),
        Err(SetupError::InvalidCompanion)
    ));
}

fn restricted_mana() {
    use crate::game::mana::{ManaSpendKind, ManaSpendPermissions, UnlimitedMana, spend_mana};
    use crate::state::Color;
    let restriction = ManaRestrictionId::from_definition(
        vizier_content_magic::ManaSpendRestrictionDefinition::NotForGenericCosts,
    )
    .unwrap();
    assert_eq!(
        restriction.definition(),
        Some(vizier_content_magic::ManaSpendRestrictionDefinition::NotForGenericCosts)
    );
    let unit = ManaUnit {
        kind: ManaKind::White,
        amount: 1.into(),
        snow: true,
        source: ObjectReference::Live(ObjectId::from_parts(1, 1)),
        produced_by: EventSeq(1),
        restrictions: vec![restriction],
        riders: vec![],
        cast_only: None,
        expires: ManaExpiry::Step,
    };
    for (requirement, allowed) in [
        (ManaRequirement::Generic(1.into()), false),
        (ManaRequirement::Colored(Color::White, 1.into()), true),
        (ManaRequirement::Snow(1.into()), true),
    ] {
        assert_eq!(
            spend_mana(
                std::slice::from_ref(&unit),
                &[requirement],
                &ManaSpendKind::Other,
                &ManaSpendPermissions::default(),
                UnlimitedMana::default()
            )
            .is_some(),
            allowed
        );
    }
}
