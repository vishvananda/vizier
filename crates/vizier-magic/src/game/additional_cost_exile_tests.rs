use crate::state::ZoneKind;
use crate::{
    AbilityActivation, CardPack, CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine,
    MagicOutcome, ManaPaymentChoice, PuzzleCard, PuzzleSetup,
};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

use super::super::test_support::object_in;

const CARDS: &str = concat!(
    r#"{"oracle_id":"3165fe8f-52d7-40f7-bb14-8f4300a564e6","name":"Night Soil","layout":"normal","mana_cost":"{1}{G}","type_line":"Enchantment","oracle_text":"{1}, Exile two creature cards from a single graveyard: Create a 1/1 green Saproling creature token.","keywords":[],"produced_mana":null}"#,
    "\n",
    r#"{"oracle_id":"f6ea2b1b-1403-4ccd-a23c-48e0e81ceb91","name":"Orgg","layout":"normal","mana_cost":"{3}{R}{R}","type_line":"Creature — Orgg","oracle_text":"Trample","keywords":["Trample"],"power":"6","toughness":"6","produced_mana":null}"#,
);
const NIGHT_SOIL: &str = "3165fe8f-52d7-40f7-bb14-8f4300a564e6";
const ORGG: &str = "f6ea2b1b-1403-4ccd-a23c-48e0e81ceb91";

fn metadata(engine: &MagicEngine, command: u64) -> MagicCommandMeta {
    MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(command),
        actor: ActorId(101),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    }
}

fn board(own_creatures: usize) -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).expect("FEM card pack");
    let night_soil = pack.id_for_oracle(NIGHT_SOIL).expect("Night Soil");
    let orgg = pack.id_for_oracle(ORGG).expect("Orgg");
    let card = |definition, owner, zone| PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![card(night_soil, PlayerId(1), ZoneKind::Battlefield)];
    cards.extend((0..own_creatures).map(|_| card(orgg, PlayerId(1), ZoneKind::Graveyard)));
    cards.push(card(orgg, PlayerId(2), ZoneKind::Graveyard));
    let mut engine = MagicEngine::new_puzzle(
        MatchId(*b"night-soil-cost1"),
        [83; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle engine");
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game")
        .players
        .get_mut(&PlayerId(1))
        .expect("player")
        .unlimited_mana = true;
    engine
}

#[test]
fn graveyard_cost_requires_enough_cards_in_one_graveyard_to_be_offered() {
    let mut engine = board(1);
    let source = object_in(&engine, None, ZoneKind::Battlefield, NIGHT_SOIL);
    let mut projection = crate::ViewerProjection::for_player_view(PlayerId(1), 1);
    assert!(
        !engine
            .project_with(&mut projection)
            .actions
            .iter()
            .any(|offer| { offer.kind == crate::VisibleActionKind::ActivateAbility })
    );
    assert_eq!(
        engine.submit(
            metadata(&engine, 1),
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 0
                },
            },
        ),
        MagicOutcome::Rejected(crate::CommandRejection::CannotPay),
    );
}

pub(super) fn assert_night_soil_exiles_two_creatures_from_one_graveyard_before_resolution() {
    super::graveyard_top::tests::top_graveyard_cost_offers_and_accepts_only_the_top_card();
    let mut engine = board(2);
    let source = object_in(&engine, None, ZoneKind::Battlefield, NIGHT_SOIL);
    let own_graveyard_objects = engine
        .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
        .to_vec();
    let other_graveyard_object = engine
        .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(2))))
        .first()
        .copied()
        .expect("opponent graveyard creature");

    let MagicOutcome::SuspendedPayment(first) = engine.submit(
        metadata(&engine, 1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    ) else {
        panic!("Night Soil should ask for graveyard cards");
    };
    assert_eq!(first.sacrifices.len(), 3);
    for mut projection in [
        crate::ViewerProjection::new(PlayerId(1), 1),
        crate::ViewerProjection::for_player_view(PlayerId(1), 1),
        crate::ViewerProjection::for_search(PlayerId(1), 1),
    ] {
        let payment = engine.project_with(&mut projection).payment.unwrap();
        assert_eq!(payment.sacrifices.len(), 3);
        assert!(
            payment
                .sacrifices
                .iter()
                .all(|offer| offer.label == "Exile")
        );
    }

    assert!(first.sacrifices.contains(&other_graveyard_object));
    let first_choice = first
        .sacrifices
        .iter()
        .copied()
        .find(|object| own_graveyard_objects.contains(object))
        .expect("own graveyard choice");

    let second_choice = own_graveyard_objects
        .iter()
        .copied()
        .find(|object| *object != first_choice)
        .expect("second own graveyard card");
    let pay = |sacrifices: Vec<_>| MagicCommand::ChoosePayment {
        decision_id: first.id,
        decision_revision: first.expected_revision,
        choice: ManaPaymentChoice::AutoPay { sacrifices },
    };
    assert_eq!(
        engine.submit(
            metadata(&engine, 1),
            pay(vec![first_choice, other_graveyard_object])
        ),
        MagicOutcome::Rejected(crate::CommandRejection::CannotPay),
        "Night Soil exiles its two cards from one graveyard"
    );
    let outcome = engine.submit(metadata(&engine, 1), pay(vec![first_choice, second_choice]));
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");

    let exiled = engine.objects_in(engine.location(ZoneKind::Exile, None));
    assert_eq!(
        exiled
            .iter()
            .filter(|object| engine.card_definition(**object) == engine.pack.id_for_oracle(ORGG))
            .count(),
        2
    );
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(2))))
            .contains(&other_graveyard_object)
    );
}
