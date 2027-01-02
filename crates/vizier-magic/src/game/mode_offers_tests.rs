use crate::game::test_support::{Driver, object_in};
use crate::state::{ModeId, ZoneKind};
use crate::{CardPack, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, ObjectId, PlayerId};

const GIFT: &str = "00000000-0000-4000-8000-000000007301";
const DEAR_GIFT: &str = "00000000-0000-4000-8000-000000007302";
const HOST: &str = "00000000-0000-4000-8000-000000007303";
const CHARM: &str = "00000000-0000-4000-8000-000000007304";
const RELIC: &str = "00000000-0000-4000-8000-000000007305";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000007301","name":"Generic Offer Gift","layout":"normal","mana_cost":"{0}","type_line":"Enchantment Creature — Spirit","oracle_text":"Bestow {0}\nEnchanted creature gets +1/+2.","power":"1","toughness":"2","keywords":["Bestow"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000007302","name":"Generic Offer Dear Gift","layout":"normal","mana_cost":"{0}","type_line":"Enchantment Creature — Spirit","oracle_text":"Bestow {X}{3}\nEnchanted creature gets +1/+2.","power":"1","toughness":"2","keywords":["Bestow"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000007303","name":"Generic Offer Host","layout":"normal","mana_cost":"{0}","type_line":"Creature — Beast","oracle_text":"","power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000007304","name":"Generic Offer Charm","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Choose one —\n• Destroy target artifact.\n• Destroy target creature."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000007305","name":"Generic Offer Relic","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}: Add {C}."}"#,
);

const ME: PlayerId = PlayerId(1);

/// A main phase with `card` in hand and `permanents` at the other side.
fn setup(card: &str, permanents: &[&str]) -> (MagicEngine, Driver, ObjectId) {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let place = |id: &str, player: u32, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner: PlayerId(player),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![place(card, 1, ZoneKind::Hand)];
    for permanent in permanents {
        cards.push(place(permanent, 2, ZoneKind::Battlefield));
    }
    for player in [1, 2] {
        cards.extend((0..10).map(|_| place(HOST, player, ZoneKind::Library)));
    }
    let setup = PuzzleSetup {
        life: [20, 20],
        cards,
    };
    let mut engine = MagicEngine::new_puzzle(MatchId([73; 16]), [73; 32], pack, &setup).unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let object = object_in(&engine, Some(ME), ZoneKind::Hand, card);
    (engine, driver, object)
}

/// Cast `card` and return the modes that its player is shown. Every mode that
/// is not shown is refused, and every one that is shown goes on.
fn shown(card: &str, permanents: &[&str]) -> Vec<u32> {
    let (mut engine, mut driver, object) = setup(card, permanents);
    let outcome = driver.submit(
        &mut engine,
        ME,
        MagicCommand::CastSpell { object },
        String::new(),
    );
    let MagicOutcome::SuspendedModes(pending) = outcome else {
        panic!("{outcome:?}");
    };
    driver.checkpoint(&engine);
    let visible = engine.project(ME).mode.expect("the modes");
    assert!(engine.project(PlayerId(2)).mode.is_none());
    assert_eq!(pending.modes, [ModeId(1), ModeId(2)], "the whole contract");
    for mode in &pending.modes {
        let mut trial = engine.clone();
        let command = pending.choose_modes(vec![*mode]).unwrap();
        let outcome = Driver::new().submit(&mut trial, ME, command, String::new());
        assert_eq!(
            visible.modes.contains(mode),
            !matches!(outcome, MagicOutcome::Rejected(_)),
            "{mode:?}: {outcome:?}"
        );
    }
    visible.modes.iter().map(|mode| mode.0).collect()
}

#[test]
fn bestow_is_shown_when_it_can_be_announced() {
    assert_eq!(shown(GIFT, &[HOST]), [1, 2]);
    assert_eq!(shown(GIFT, &[]), [1], "no creature to enchant");
    assert_eq!(shown(DEAR_GIFT, &[HOST]), [1], "no X can be paid");
}

#[test]
fn a_mode_without_a_legal_target_is_not_shown() {
    assert_eq!(shown(CHARM, &[HOST, RELIC]), [1, 2]);
    assert_eq!(shown(CHARM, &[HOST]), [2]);
    assert_eq!(shown(CHARM, &[RELIC]), [1]);
}

#[test]
fn a_view_shows_only_recorded_modes_in_their_order() {
    let (mut engine, mut driver, object) = setup(CHARM, &[HOST]);
    driver.submit(
        &mut engine,
        ME,
        MagicCommand::CastSpell { object },
        String::new(),
    );
    let visible = engine.project(ME).mode.expect("the modes");
    let graph = engine.semantic_reference_graph(ME).expect("the graph");
    let pending = graph.pending_modes.expect("the recorded modes");
    assert_eq!(pending.modes, [ModeId(1), ModeId(2)]);
    assert!(super::shows(&visible, &pending));

    let accepts = |modes: &[u32], minimum, maximum| {
        let mut changed = visible.clone();
        changed.modes = modes.iter().copied().map(ModeId).collect();
        (changed.minimum, changed.maximum) = (minimum, maximum);
        super::shows(&changed, &pending)
    };
    assert!(accepts(&[1, 2], 1, 1));
    assert!(accepts(&[1], 1, 1));
    assert!(!accepts(&[], 1, 1), "no choice");
    assert!(!accepts(&[3], 1, 1), "a mode of no offer");
    assert!(!accepts(&[2, 1], 1, 1), "another order");
    assert!(!accepts(&[2, 2], 1, 1), "a mode twice");
    assert!(!accepts(&[2], 0, 1), "another minimum");
    assert!(!accepts(&[2], 1, 2), "another maximum");

    let mut resolution = pending.clone();
    let crate::SemanticPendingSubject::Cast(spell) = pending.subject else {
        panic!("{:?}", pending.subject);
    };
    resolution.subject = crate::SemanticPendingSubject::ResolutionSpell(spell);
    assert!(
        !super::shows(&visible, &resolution),
        "a resolution shows all of its modes"
    );
}
