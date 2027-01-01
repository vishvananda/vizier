//! Bottom-card grants never tell an observer which cards are permanent spells.
use crate::hidden_grants::{
    A, B, BEAR, FOREST, SHOCK, cast, check_forgeries, fixture, next_main, private_roots, rejected,
    until_exile,
};
use crate::knight::{object_in, root_with_graph};
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{MagicCommand, MagicEngine, SemanticEffectState};

const SOURCE: &str = include_str!("arvinox.jsonl");
const ARVINOX: &str = "9abecd23-a2d9-43c7-8d01-f8afdc53026e";

fn end_step(prize: &str) -> MagicEngine {
    let mut game = fixture(SOURCE, ARVINOX, prize);
    until_exile(&mut game, None);
    game
}

fn public_effects(game: &MagicEngine) -> Vec<SemanticEffectState> {
    let mut effects = Vec::new();
    root_with_graph(game, B, |graph| effects.clone_from(&graph.effects)).unwrap();
    assert!(!effects.is_empty());
    effects
}

#[test]
fn private_permanent_grant_pays_after_a_turn_in_both_roots() {
    let game = end_step(BEAR);
    check_forgeries(&game);
    for mut copy in private_roots(&game, BEAR) {
        let object = object_in(&copy, None, ZoneKind::Exile, BEAR);
        rejected(&copy, &MagicCommand::CastSpell { object });
        next_main(&mut copy);
        let resolved = cast(copy, BEAR);
        let permanent = object_in(&resolved, None, ZoneKind::Battlefield, BEAR);
        assert_eq!(resolved.object_owner(permanent), Some(B));
        assert_eq!(
            resolved
                .current_characteristics(permanent)
                .unwrap()
                .controller,
            Some(A)
        );
    }
}

#[test]
fn opaque_grant_is_identical_for_spell_land_and_instant() {
    let effects = public_effects(&end_step(BEAR));
    for prize in [FOREST, SHOCK] {
        let game = end_step(prize);
        assert_eq!(public_effects(&game), effects);
        for mut copy in private_roots(&game, prize) {
            next_main(&mut copy);
            let object = object_in(&copy, None, ZoneKind::Exile, prize);
            let command = if prize == FOREST {
                MagicCommand::PlayLand { object }
            } else {
                MagicCommand::CastSpell { object }
            };
            rejected(&copy, &command);
        }
    }
}
