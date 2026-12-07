use super::{meta, object_in};
use crate::state::ZoneKind;
use crate::{
    CardPack, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, VisibleActionKind,
};
use vizier_core::{MatchId, PlayerId};

const SOURCE: &str = "00000000-0000-4000-8000-000000007801";
const SPELL: &str = "00000000-0000-4000-8000-000000007802";

fn fixture(amount: usize, symbol: &str) -> MagicEngine {
    let output = symbol.repeat(amount);
    let source = format!(
        r#"{{"oracle_id":"{SOURCE}","name":"Mana Output Source","layout":"normal","type_line":"Artifact","oracle_text":"{{T}}: Add {output}."}}"#
    );
    let spell = format!(
        r#"{{"oracle_id":"{SPELL}","name":"Payment Test","layout":"normal","type_line":"Creature","mana_cost":"{{1}}","oracle_text":"","power":"1","toughness":"1"}}"#
    );
    let pack = CardPack::from_json_lines(&format!("{source}\n{spell}")).expect("pack");
    let cards = [(SOURCE, ZoneKind::Battlefield), (SPELL, ZoneKind::Hand)].map(|(oracle, zone)| {
        PuzzleCard {
            definition: pack.id_for_oracle(oracle).expect("definition"),
            owner: PlayerId(1),
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        }
    });
    MagicEngine::new_puzzle(
        MatchId([78; 16]),
        [78; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: cards.to_vec(),
        },
    )
    .expect("puzzle")
}

#[test]
fn mana_output_labels_preserve_production_amount_in_actions_and_payments() {
    for (amount, expected) in [(1, "{C}"), (2, "{C}{C}"), (3, "{C}{C}{C}"), (7, "7 × {C}")] {
        let mut engine = fixture(amount, "{C}");
        let offer = engine
            .project(PlayerId(1))
            .actions
            .into_iter()
            .find(|offer| offer.kind == VisibleActionKind::ActivateManaAbility)
            .expect("mana offer");
        assert_eq!(offer.label, format!("Add {expected}"));
        let card = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SPELL);
        let result = engine.submit(
            meta(&engine, PlayerId(1), 1),
            MagicCommand::CastSpell { object: card },
        );
        assert!(
            matches!(result, MagicOutcome::SuspendedPayment(_)),
            "{result:?}"
        );
        let payment = engine.project(PlayerId(1)).payment.expect("payment");
        assert_eq!(payment.sources[0].output, expected);
    }
}

#[test]
fn mana_output_labels_preserve_colored_quantity() {
    let mut engine = fixture(3, "{U}");
    let offer = engine
        .project(PlayerId(1))
        .actions
        .into_iter()
        .find(|offer| offer.kind == VisibleActionKind::ActivateManaAbility)
        .expect("mana offer");
    assert_eq!(offer.label, "Add {U}{U}{U}");
    let card = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SPELL);
    let result = engine.submit(
        meta(&engine, PlayerId(1), 1),
        MagicCommand::CastSpell { object: card },
    );
    assert!(
        matches!(result, MagicOutcome::SuspendedPayment(_)),
        "{result:?}"
    );
    assert_eq!(
        engine
            .project(PlayerId(1))
            .payment
            .expect("payment")
            .sources[0]
            .output,
        "{U}{U}{U}"
    );
}
