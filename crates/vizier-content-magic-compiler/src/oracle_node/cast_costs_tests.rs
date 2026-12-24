//! Casting conditions and costs that are lowered node by node.

use crate::gather::Gather as _;
use crate::{CompiledAbility, CompiledCard, default_ruleset};
use vizier_rules::{IntegerComparison, ObjectReduction, Operation, PlayerScope, QueryKind};

fn source(name: &str, kind: &str, text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000c05",
        "name": name, "layout": "normal", "type_line": kind, "mana_cost": "{1}{W}",
        "oracle_text": text,
    })
    .to_string()
}

fn compile(text: &str) -> Result<CompiledCard, String> {
    crate::compile_oracle_fixture(
        &source("Generic Timed Spell", "Instant", text),
        &default_ruleset().unwrap(),
    )
    .map_err(|coverage| format!("{coverage:?}"))
}

fn casting_conditions(card: &CompiledCard) -> Vec<&CompiledAbility> {
    card.abilities
        .iter()
        .filter(|ability| ability.mechanic_id == "casting.condition")
        .collect()
}

#[test]
fn a_casting_restriction_is_one_condition_of_the_spell() {
    for clause in [
        "Cast this spell only during your turn.",
        "Cast this spell only during an opponent's turn.",
        "Cast this spell only during combat.",
        "Cast this spell only during your end step.",
        "Cast this spell only before attackers are declared.",
        "Cast this spell only during combat on your turn.",
        "Cast this spell only during combat on an opponent's turn.",
        "Cast this spell only during combat after blockers are declared.",
        "Cast this spell only during the declare blockers step on an opponent's turn.",
        "Cast this spell only before combat or during combat before blockers are declared.",
        "Cast this spell only if you control two or more Vampires.",
        "Cast this spell only if you've cast another spell this turn.",
    ] {
        let card = compile(&format!("{clause}\nDraw a card."))
            .unwrap_or_else(|error| panic!("{clause}: {error}"));
        assert!(card.card.casting_restrictions.is_empty(), "{clause}");
        let [condition] = casting_conditions(&card)[..] else {
            panic!("{clause}: one casting condition")
        };
        assert!(condition.condition_program.is_some(), "{clause}");
        let linked =
            crate::ruleset_for_cards(&default_ruleset().unwrap(), std::slice::from_ref(&card))
                .unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn a_casting_restriction_that_cannot_be_read_exactly_refuses() {
    // "Attacked this step" has no meaning outside that step.
    let clause = "Cast this spell only during the declare blockers step and only if you've been attacked this step.";
    assert!(
        compile(&format!("{clause}\nDraw a card.")).is_err(),
        "{clause}"
    );
}

/// "Fewer than each opponent" is fewer than the opponent who has the fewest.
#[test]
fn a_count_below_each_opponent_is_below_the_smallest_of_them() {
    let clause = "Cast this spell only if you control fewer creatures than each opponent.";
    let card = compile(&format!("{clause}\nDraw a card."))
        .unwrap_or_else(|error| panic!("{clause}: {error}"));
    let [condition] = casting_conditions(&card)[..] else {
        panic!("{clause}: one casting condition")
    };
    let operations = &condition
        .condition_program
        .as_ref()
        .expect("a condition program")
        .operations;
    let constant = |register| {
        operations.iter().find_map(|operation| {
            if let Operation::ConstInt { out, value } = operation
                && *out == register
            {
                Some(*value)
            } else {
                None
            }
        })
    };
    let (extreme, inputs) = operations
        .iter()
        .find_map(|operation| {
            if let Operation::Query {
                out,
                kind: QueryKind::PlayerGroupExtreme,
                inputs,
            } = operation
            {
                Some((*out, inputs))
            } else {
                None
            }
        })
        .expect("one read over the opponents");
    let [_, _, visited, reduction] = inputs.as_slice() else {
        panic!("{operations:?}");
    };
    assert_eq!(
        constant(*visited),
        Some(i64::from(PlayerScope::Opponents.tag()))
    );
    assert_eq!(
        constant(*reduction),
        Some(i64::from(ObjectReduction::Minimum.tag()))
    );
    assert!(
        operations.iter().any(|operation| matches!(
            operation,
            Operation::CompareInt {
                right,
                comparison: IntegerComparison::LessThan,
                ..
            } if *right == extreme
        )),
        "{operations:?}"
    );
}

#[test]
fn a_face_local_casting_condition_refuses() {
    let split = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000c06",
        "name": "Left // Right", "layout": "split", "card_faces": [
            {"name": "Left", "type_line": "Instant", "mana_cost": "{U}",
             "oracle_text": "Cast this spell only during your turn.\nDraw a card."},
            {"name": "Right", "type_line": "Instant", "mana_cost": "{U}",
             "oracle_text": "Draw a card."},
        ],
    });
    assert!(
        crate::compile_oracle_fixture(&split.to_string(), &default_ruleset().unwrap()).is_err()
    );
}

fn creature(text: &str, keyword: &str) -> Result<CompiledCard, String> {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000c07",
        "name": "Generic Declared Cost", "layout": "normal", "type_line": "Creature — Human",
        "mana_cost": "{3}{B}", "oracle_text": text, "power": "2", "toughness": "2",
        "keywords": [keyword],
    });
    crate::compile_oracle_fixture(&source.to_string(), &default_ruleset().unwrap())
        .map_err(|coverage| format!("{coverage:?}"))
}

#[test]
fn a_morph_cost_is_a_list_of_payment_components() {
    for text in [
        "Morph—Pay 5 life.",
        "Morph—Discard a card.",
        "Morph—Return two Islands you control to their owner's hand.",
        "Morph—Return a Bird you control to its owner's hand.",
        "Morph—Sacrifice another creature.",
        "Morph—Sacrifice two Mountains.",
    ] {
        let card = creature(text, "Morph").unwrap_or_else(|error| panic!("{text}: {error}"));
        let [morph] = &card.abilities[..] else {
            panic!("{text}: one special action")
        };
        let activation = morph.spec.activation.as_ref().expect("turn-up cost");
        assert!(
            activation
                .mana_cost
                .as_ref()
                .is_some_and(|cost| cost.symbols.is_empty()),
            "{text}"
        );
        assert_eq!(morph.spec.additional_costs.len(), 1, "{text}");
        let linked =
            crate::ruleset_for_cards(&default_ruleset().unwrap(), std::slice::from_ref(&card))
                .unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

/// A revealed card of a stated color is a payment component (rule 701.20a).
#[test]
fn a_morph_cost_can_reveal_a_card() {
    let text = "Morph—Reveal a white card in your hand.";
    assert!(creature(text, "Morph").is_ok(), "{text}");
}

#[test]
fn a_declared_cost_that_nothing_pays_refuses() {
    for (text, keyword) in [
        // `warp::cost` reads mana and life only.
        ("Warp—{B}, Discard a card.", "Warp"),
        // A casting procedure starts from a mana cost.
        ("Warp—Pay 2 life.", "Warp"),
    ] {
        assert!(creature(text, keyword).is_err(), "{text}");
    }
}

#[test]
fn a_kicker_cost_that_is_not_mana_is_a_component_of_the_face() {
    for text in [
        "Kicker—Sacrifice a creature.",
        "Kicker—Sacrifice two lands.",
        "Kicker—Return a creature you control to its owner's hand.",
        "Kicker—Pay 3 life.",
    ] {
        let card = creature(
            &format!(
                "{text}\nIf this creature was kicked, it enters with two +1/+1 counters on it."
            ),
            "Kicker",
        )
        .unwrap_or_else(|error| panic!("{text}: {error}"));
        assert_eq!(
            card.card.faces[0].kicker_additional_costs.len(),
            1,
            "{text}"
        );
        let linked =
            crate::ruleset_for_cards(&default_ruleset().unwrap(), std::slice::from_ref(&card))
                .unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let face = &catalog.faces[0];
        assert_eq!(face.kicker_additional_costs.len(), 1, "{text}");
    }
}

#[test]
fn a_kicker_cost_that_hides_a_card_refuses() {
    for text in [
        "Kicker—{2}{B}, Discard a creature card.",
        "Kicker—Discard a card.",
    ] {
        assert!(
            creature(
                &format!("{text}\nIf this creature was kicked, you gain 2 life."),
                "Kicker"
            )
            .is_err(),
            "{text}"
        );
    }
}

fn sorcery(mana_cost: &str, text: &str) -> Result<CompiledCard, String> {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000c08",
        "name": "Generic Discard Sorcery", "layout": "normal", "type_line": "Sorcery",
        "mana_cost": mana_cost, "oracle_text": text,
    });
    crate::compile_oracle_fixture(&source.to_string(), &default_ruleset().unwrap())
        .map_err(|coverage| format!("{coverage:?}"))
}

#[test]
fn discard_x_cards_is_one_component_that_binds_the_spell_x() {
    for (mana_cost, cost, permanent_type) in [
        ("{X}{R}", "discard X cards", None),
        ("{R}", "discard X cards", None),
        (
            "{X}{R}",
            "discard X land cards",
            Some(crate::PermanentType::Land),
        ),
    ] {
        let text =
            format!("As an additional cost to cast this spell, {cost}.\nDestroy X target lands.");
        let card = sorcery(mana_cost, &text).unwrap_or_else(|error| panic!("{cost}: {error}"));
        let discards: Vec<_> = card
            .abilities
            .iter()
            .flat_map(|ability| &ability.spec.additional_costs)
            .gather();
        assert_eq!(
            discards,
            [&crate::AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::DiscardXCards(permanent_type)
            )],
            "{cost}"
        );
        let linked =
            crate::ruleset_for_cards(&default_ruleset().unwrap(), std::slice::from_ref(&card))
                .unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn discard_x_cards_of_a_kind_the_payment_cannot_read_refuses() {
    for cost in ["discard X red cards", "discard X cards at random"] {
        let text =
            format!("As an additional cost to cast this spell, {cost}.\nDestroy X target lands.");
        assert!(sorcery("{X}{R}", &text).is_err(), "{cost}");
    }
}
