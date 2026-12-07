//! Recipient impact review: this packet composes existing damage-death replacement,
//! creature-count, convoke, dash, mobilize, cascade, token and keyword-grant shapes.
//! `compiler_group_keyword` and the characteristic-effect runtime retain the existing
//! ability-controller selection and duration representation; no representation changes.
//! Positive/negative foundation proofs include
//! `foundation.effects.damage_death_rider_later_death`,
//! `foundation.effects.damage_death_rider_expires`,
//! `foundation.casting.dash_colored_cost`,
//! `foundation.casting.dash_normal_no_haste`,
//! `foundation.casting.cascade_casts_lesser_nonland`, and
//! `foundation.casting.cascade_declines_cast`; additional links are in the shards.
//! This is native evidence. Recipient support remains unverified pending an exact
//! report from the unified integration checkout.

use vizier_core::{MatchId, PlayerId};

use super::{CARDS, MagicCommand, committed, meta};

const SOURCE: &str = "00000000-0000-4000-8000-000000009981";
const ALLY: &str = "00000000-0000-4000-8000-000000009982";
const OPPONENT: &str = "00000000-0000-4000-8000-000000009983";
const GROUND: &str = "00000000-0000-4000-8000-000000009984";
const BLOCKER: &str = "00000000-0000-4000-8000-000000009985";

pub(super) fn sacrificed_activated_source_grants_flying_to_its_controllers_creatures() {
    let cards = format!(
        "{CARDS}\n{}\n{}\n{}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009981","name":"Generic Flying Enchantment","layout":"normal","mana_cost":"{0}","type_line":"Enchantment","oracle_text":"Sacrifice this enchantment: Creatures you control gain flying until end of turn.\nCascade (When you cast this spell, exile cards from the top of your library until you exile a nonland card that costs less. You may cast it without paying its mana cost. Put the exiled cards on the bottom in a random order.)","keywords":["Cascade"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009982","name":"Generic Ally","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"","power":"2","toughness":"2"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009983","name":"Generic Opponent Creature","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"","power":"2","toughness":"2"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009984","name":"Generic Ground Creature","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"","power":"2","toughness":"2"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009985","name":"Generic Flyer Only Blocker","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"Flying\nThis creature can block only creatures with flying.","power":"2","toughness":"2","keywords":["Flying"]}"#,
    );
    let (mut engine, _, _, own, opposing) = super::super::test_support::setup_battlefield(
        MatchId(*b"sacrifice-keywd!"),
        &cards,
        &[SOURCE, ALLY, GROUND],
        &[OPPONENT, BLOCKER],
    );
    engine.set_execution_mode(super::ExecutionMode::Production);

    let [source, ally, ground] = own.as_slice() else {
        panic!("source, ally and ground creature");
    };
    let [opponent, blocker] = opposing.as_slice() else {
        panic!("opponent creature and flyer blocker");
    };
    let activation = MagicCommand::ActivateAbility {
        activation: crate::AbilityActivation {
            source: *source,
            ability_ordinal: 0,
        },
    };
    committed(&engine.submit(meta(&engine, PlayerId(1), 1), activation));

    for command_id in 2..=3 {
        let player = engine.priority_holder().expect("priority holder");
        committed(&engine.submit(
            meta(&engine, player, command_id),
            MagicCommand::PassPriority,
        ));
    }

    let flying = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Flying")
        .expect("Flying keyword");
    assert!(
        engine
            .current_characteristics(*ally)
            .unwrap()
            .keywords
            .contains(&flying)
    );
    assert!(
        engine
            .current_characteristics(*ground)
            .unwrap()
            .keywords
            .contains(&flying)
    );
    assert!(
        !engine
            .current_characteristics(*opponent)
            .unwrap()
            .keywords
            .contains(&flying)
    );
    assert!(engine.can_block_attacker(*blocker, *ally));
    assert!(!engine.can_block_attacker(*blocker, *opponent));
    assert!(engine.rules_query().object(*source).is_none());
}
