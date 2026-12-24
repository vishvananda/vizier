//! A zone domain costs one indexed source for each card, not a scan of the
//! permanents.

use vizier_content_magic::CardDefId;
use vizier_core::{MatchId, ObjectId};

use crate::state::{ObjectRole, StaticContributionSourceScope, ZoneKind};
use crate::{CardPack, MagicEngine};

const MANY: usize = 1_000;

fn pack() -> CardPack {
    CardPack::from_json_lines(concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000981","name":"Zone Foundry","layout":"normal","mana_cost":"{2}{B}{B}","type_line":"Enchantment","oracle_text":"Creatures you control are artifacts in addition to their other types. The same is true for creature spells you control and creature cards you own that aren't on the battlefield."}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000982","name":"Zone Bear","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#,
    ))
    .unwrap()
}

fn engine(pack: CardPack, cards: &[(CardDefId, ZoneKind, usize)]) -> MagicEngine {
    crate::game::test_support::crowded_engine(MatchId([81; 16]), pack, cards)
}

/// The graveyard cards, with the sources that each one reads.
fn graveyard(engine: &MagicEngine) -> Vec<(ObjectId, usize)> {
    engine
        .state
        .active_objects()
        .filter(|(_, object)| matches!(object.role, ObjectRole::ZoneCard))
        .map(|(id, _)| {
            let sources = engine
                .state
                .static_contribution_sources_for_object(
                    engine.pack.catalog(),
                    &engine.characteristic_rules,
                    StaticContributionSourceScope::All,
                    id,
                )
                .unwrap();
            (id, sources.len())
        })
        .collect()
}

fn is_artifact(engine: &MagicEngine, object: ObjectId) -> bool {
    let artifact = engine
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Artifact")
        .unwrap();
    crate::state::derive_characteristics_shared(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        object,
    )
    .unwrap()
    .type_line
    .card_types
    .contains(&artifact)
}

#[test]
fn a_thousand_cards_read_only_the_sources_that_reach_their_zone() {
    for foundries in [0, 1] {
        let pack = pack();
        let bear = pack.id_for_name("Zone Bear").unwrap();
        let foundry = pack.id_for_name("Zone Foundry").unwrap();
        let engine = engine(
            pack,
            &[
                (bear, ZoneKind::Battlefield, MANY),
                (bear, ZoneKind::Graveyard, MANY),
                (foundry, ZoneKind::Battlefield, foundries),
            ],
        );
        let cards = graveyard(&engine);
        assert_eq!(cards.len(), MANY);
        // The permanents are no source of a card: only the foundry is.
        assert!(cards.iter().all(|&(_, sources)| sources == foundries));
        assert!(
            cards
                .iter()
                .all(|&(card, _)| is_artifact(&engine, card) == (foundries == 1))
        );
    }
}
