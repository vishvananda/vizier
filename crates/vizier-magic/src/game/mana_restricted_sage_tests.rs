use super::{MagicCommand, MagicEngine, MatchId, PlayerId, ZoneKind, committed, meta, object_in};
use crate::state::{ManaKind, ObjectRole};
use crate::{MagicOutcome, ManaAbilityActivation, ManaPaymentChoice, PuzzleCard, PuzzleSetup};

const SAGE: &str = "00000000-0000-0000-0000-000000000001";
const CREATURE: &str = "00000000-0000-0000-0000-000000000002";
const NONCREATURE: &str = "00000000-0000-0000-0000-000000000003";
const CARDS: &str = r#"
{"oracle_id":"00000000-0000-0000-0000-000000000001","name":"Generic Restricted Sage","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Human Druid","oracle_text":"{T}: Add three mana of any one color. Spend this mana only to cast creature spells.","power":"0","toughness":"1","keywords":[],"produced_mana":null}
{"oracle_id":"00000000-0000-0000-0000-000000000002","name":"Generic Creature Spell","layout":"normal","mana_cost":"{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2","keywords":[],"produced_mana":null}
{"oracle_id":"00000000-0000-0000-0000-000000000003","name":"Generic Green Noncreature Spell","layout":"normal","mana_cost":"{G}{G}{G}","type_line":"Sorcery","oracle_text":"You gain 1 life.","keywords":[],"produced_mana":null}
"#;

pub(super) fn somberwald_sage_mana_cannot_cast_a_noncreature_spell() {
    let pack = crate::game::test_support::node_fixture_pack(CARDS);
    let sage_definition = pack.id_for_oracle(SAGE).expect("Sage definition");
    let sage_abilities = pack.abilities(sage_definition);
    let sage_activation = sage_abilities[0]
        .activation
        .as_ref()
        .expect("Sage activation");
    assert_eq!(sage_activation.mana_spend_restrictions.len(), 1);

    let sage = PuzzleCard {
        definition: sage_definition,
        owner: PlayerId(1),
        zone: ZoneKind::Battlefield,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let sage_two = PuzzleCard {
        definition: sage_definition,
        owner: PlayerId(1),
        zone: ZoneKind::Battlefield,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let creature = PuzzleCard {
        definition: pack.id_for_oracle(CREATURE).expect("creature definition"),
        owner: PlayerId(1),
        zone: ZoneKind::Hand,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let noncreature = PuzzleCard {
        definition: pack
            .id_for_oracle(NONCREATURE)
            .expect("noncreature definition"),
        owner: PlayerId(1),
        zone: ZoneKind::Hand,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut engine = MagicEngine::new_puzzle(
        MatchId([173; 16]),
        [173; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![sage, sage_two, creature, noncreature],
        },
    )
    .expect("puzzle");
    let sage_one = object_in(&engine, None, ZoneKind::Battlefield, SAGE);
    let sage_two = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| {
            *object != sage_one && engine.card_definition(*object) == Some(sage_definition)
        })
        .expect("second Sage");
    let creature = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, CREATURE);
    let noncreature = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, NONCREATURE);

    committed(&engine.submit(
        meta(&engine, PlayerId(1), 1),
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: sage_one,
                ability_ordinal: 0,
                mana_kind: Some(ManaKind::Green.into()),
                sacrifice: None,
                counters_removed: None,
            },
        },
    ));
    committed(&engine.submit(
        meta(&engine, PlayerId(1), 2),
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: sage_two,
                ability_ordinal: 0,
                mana_kind: Some(ManaKind::Green.into()),
                sacrifice: None,
                counters_removed: None,
            },
        },
    ));
    assert!(matches!(
        engine.state.objects().get(sage_one).map(|object| &object.role),
        Some(ObjectRole::Permanent(permanent)) if permanent.tapped
    ));
    assert!(matches!(
        engine.state.objects().get(sage_two).map(|object| &object.role),
        Some(ObjectRole::Permanent(permanent)) if permanent.tapped
    ));
    let mana = &engine.player(PlayerId(1)).expect("player").mana;
    assert_eq!(mana.len(), 2);
    assert!(mana.iter().all(|unit| unit.amount == 3.into()));
    assert!(mana.iter().all(|unit| unit.restrictions.len() == 1));

    crate::game::test_support::assert_recipient_roots(&engine);
    let MagicOutcome::SuspendedPayment(payment) = engine.submit(
        meta(&engine, PlayerId(1), 3),
        MagicCommand::CastSpell { object: creature },
    ) else {
        panic!("creature spell payment choice")
    };
    committed(&engine.submit(
        meta(&engine, PlayerId(1), 3),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    ));
    let remaining = &engine.player(PlayerId(1)).expect("player").mana;
    assert_eq!(remaining.len(), 2);
    assert!(remaining.iter().any(|unit| unit.amount == 2.into()));
    assert!(remaining.iter().any(|unit| unit.amount == 3.into()));
    assert!(remaining.iter().all(|unit| unit.restrictions.len() == 1));
    // Resolve the creature before testing a sorcery, so timing cannot explain
    // the refusal. Passing priority here does not cross a mana-emptying step.
    committed(&engine.submit(meta(&engine, PlayerId(1), 4), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, PlayerId(2), 5), MagicCommand::PassPriority));
    assert_eq!(
        engine.objects_in(engine.location(ZoneKind::Battlefield, None)).iter()
            .filter(|object| engine.card_definition(**object) == engine.pack.id_for_oracle(CREATURE)).count(),
        1,
    );
    // Partially spent units keep their restrictions after both sources leave.
    let requests = [sage_one, sage_two].map(|source| {
        crate::state::ZoneChangeRequest::move_to(
            source,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Graveyard, Some(PlayerId(1))),
            crate::state::RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )
    });
    let batch = engine.zone_batch(&requests).expect("source departure");
    let command = meta(&engine, PlayerId(1), 6);
    committed(&engine.commit(
        command,
        crate::state::RulesSource::Rule(crate::state::RuleTag(998)),
        vec![crate::state::MagicEventKind::ZoneChanged(batch)],
    ));
    let remaining = &engine.player(PlayerId(1)).unwrap().mana;
    assert_eq!(remaining.len(), 2);
    assert!(remaining.iter().all(|unit| unit.restrictions.len() == 1));
    assert!(matches!(
        engine.submit(
            meta(&engine, PlayerId(1), 7),
            MagicCommand::CastSpell {
                object: noncreature,
            },
        ),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(engine.player(PlayerId(1)).expect("player").mana.len(), 2);
}
