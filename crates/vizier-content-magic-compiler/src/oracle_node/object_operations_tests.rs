//! Operations on objects (rules 115.7, 122.5, 701.3, 701.6, 701.21).

use super::CompilePath;
use super::tests::probe_source;
use vizier_rules::{ActionKind, Operation, Program, QueryKind};

fn source(type_line: &str, mana_cost: &str, text: &str) -> crate::CardSource {
    let mut source = probe_source(type_line, text);
    source.mana_cost = Some(mana_cost.to_owned());
    if type_line.contains("Creature") {
        source.power = Some("2".to_owned());
        source.toughness = Some("2".to_owned());
    }
    source
}

/// The record of a printed card. The grammar reads many sentences only in the
/// form that a card prints.
fn printed(record: serde_json::Value) -> crate::CardSource {
    serde_json::from_value(record).unwrap()
}

fn lowered(type_line: &str, mana_cost: &str, text: &str) -> Vec<Program> {
    lowered_card(source(type_line, mana_cost, text))
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "each caller builds the source for one call"
)]
fn lowered_card(source: crate::CardSource) -> Vec<Program> {
    let text = source.oracle_text.clone().unwrap_or_default();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{text}: {:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap_or_else(|error| {
        panic!("{text}: {error:?} {:?}", compiler.audit_nodes(&source));
    });
    let programs = card
        .abilities
        .iter()
        .map(|ability| ability.program.clone())
        .collect();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    programs
}

fn refused(type_line: &str, mana_cost: &str, text: &str) {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (_, card) = compiler.compile_with_path(&source(type_line, mana_cost, text), &rules);
    assert!(card.is_err(), "{text}");
}

fn operations(programs: &[Program]) -> Vec<&Operation> {
    let mut pending: Vec<&Operation> = programs.iter().flat_map(|p| &p.operations).collect();
    let mut all = Vec::new();
    while let Some(operation) = pending.pop() {
        all.push(operation);
        for block in vizier_rules::register_flow::blocks(operation) {
            pending.extend(block);
        }
    }
    all
}

fn applies(programs: &[Program], expected: ActionKind) -> bool {
    operations(programs)
        .iter()
        .any(|op| matches!(op, Operation::ApplyAction { kind, .. } if *kind == expected))
}

#[test]
fn a_sacrifice_after_another_instruction_reads_the_controlled_object() {
    for (type_line, text) in [
        (
            "Artifact",
            "{2}: This artifact deals 1 damage to any target. Sacrifice this artifact.",
        ),
        (
            "Creature — Goblin",
            "When another creature enters, sacrifice this creature and it deals 3 damage to target player or planeswalker.",
        ),
    ] {
        let programs = lowered(type_line, "{1}", text);
        assert!(
            applies(&programs, ActionKind::BatchSacrifice),
            "{text}: {programs:?}"
        );
    }
}

#[test]
fn the_controller_of_a_permanent_sacrifices_it() {
    let programs = lowered_card(printed(serde_json::json!({
        "oracle_id": "4d80bac5-ce62-4c5c-873a-ce81d2697842",
        "name": "Mercy Killing",
        "layout": "normal",
        "mana_cost": "{2}{G/W}",
        "type_line": "Instant",
        "oracle_text": "Target creature's controller sacrifices it, then creates X 1/1 green and white Elf Warrior creature tokens, where X is that creature's power.",
        "keywords": [],
    })));
    assert!(
        applies(&programs, ActionKind::SacrificeObject),
        "{programs:?}"
    );
}

#[test]
fn a_computed_count_bounds_one_joint_choice() {
    for (type_line, cost, text) in [
        (
            "Sorcery",
            "{X}{B}",
            "Each player sacrifices X lands of their choice.",
        ),
        (
            "Sorcery",
            "{1}",
            "Each player sacrifices a land of their choice for each card in your hand.",
        ),
        (
            "Sorcery",
            "{1}",
            "Target player sacrifices half the creatures they control of their choice, rounded up.",
        ),
    ] {
        let programs = lowered(type_line, cost, text);
        assert!(
            applies(&programs, ActionKind::PlayersObjectSelection),
            "{text}: {programs:?}"
        );
        assert!(applies(&programs, ActionKind::BatchSacrifice), "{text}");
    }
}

#[test]
fn a_sacrifice_without_a_value_or_a_holder_stays_refused() {
    refused(
        "Sorcery",
        "{1}",
        "Each player sacrifices X lands of their choice.",
    );
}

/// Rules 107.1a and 608.2h: the fraction is of the visited player's own
/// creatures, read in that player's visit, and one event takes all of them.
#[test]
fn a_fraction_of_each_players_own_permanents_is_counted_in_their_visit() {
    let text = "Each opponent sacrifices a tenth of the creatures they control of their choice, rounded up.";
    let programs = lowered("Sorcery", "{1}", text);
    let root = &programs[0].operations;
    // The loop visits every player and its body is guarded to the opponents.
    let (player, visit) = root
        .iter()
        .find_map(|operation| {
            let Operation::ForEach {
                item, operations, ..
            } = operation
            else {
                return None;
            };
            Some((*item, operations))
        })
        .unwrap_or_else(|| panic!("a visit of each player: {programs:?}"));
    let guarded = visit
        .iter()
        .find_map(|operation| {
            let Operation::If {
                then_operations, ..
            } = operation
            else {
                return None;
            };
            Some(then_operations)
        })
        .unwrap_or_else(|| panic!("a guard of the opponents: {programs:?}"));
    assert!(
        visit.iter().any(|operation| matches!(
            operation,
            Operation::Query {
                kind: QueryKind::PlayersAreOpponents,
                ..
            }
        )),
        "{programs:?}"
    );
    let own = guarded
        .iter()
        .find_map(|operation| {
            if let Operation::SelectMatching { out, inputs, .. } = operation
                && inputs.contains(&player)
            {
                Some(*out)
            } else {
                None
            }
        })
        .unwrap_or_else(|| panic!("the visited player's creatures: {programs:?}"));
    let size = guarded
        .iter()
        .find_map(|operation| {
            if let Operation::Query {
                out,
                kind: QueryKind::ObjectSetSize,
                inputs,
            } = operation
                && inputs.as_slice() == [own]
            {
                Some(*out)
            } else {
                None
            }
        })
        .unwrap_or_else(|| panic!("the count of their creatures: {programs:?}"));
    assert!(
        guarded.iter().any(|operation| matches!(
            operation,
            Operation::CheckedDivide {
                dividend,
                rounding: vizier_rules::IntegerDivisionRounding::Ceiling,
                ..
            } if *dividend == size
        )),
        "{programs:?}"
    );
    // One event after the visits takes what every opponent chose.
    assert!(
        root.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::BatchSacrifice,
                ..
            }
        )),
        "{programs:?}"
    );
    assert!(
        operations(&programs)
            .iter()
            .any(|operation| matches!(operation, Operation::ConstInt { value: 10, .. })),
        "{programs:?}"
    );
}

#[test]
fn restricted_mana_can_follow_another_instruction() {
    let programs = lowered(
        "Sorcery",
        "{1}",
        "You gain 2 life. Add {R}{R}. Spend this mana only to cast creature spells.",
    );
    assert!(applies(&programs, ActionKind::AddResource), "{programs:?}");
}

#[test]
fn a_spending_limit_that_payment_cannot_test_stays_refused() {
    let text = "{T}: Add one mana of any color in your commander's color identity. When that mana is spent to cast a creature spell that shares a creature type with your commander, scry 1.";
    refused("Land", "", text);
}

#[test]
fn an_effect_attaches_any_set_to_one_host() {
    for (type_line, text) in [
        (
            "Creature — Soldier",
            "{T}: Attach target Equipment you control to target creature you control.",
        ),
        (
            "Creature — Soldier",
            "{1}: Attach all Equipment you control to this creature.",
        ),
    ] {
        let programs = lowered(type_line, "{1}", text);
        assert!(
            applies(&programs, ActionKind::AttachObjects),
            "{text}: {programs:?}"
        );
    }
}

#[test]
fn the_actor_chooses_which_attachments_move() {
    for record in [
        serde_json::json!({
            "oracle_id": "56940b6c-90ab-491b-a88a-4cd4a8adfbdb",
            "name": "Heavenly Blademaster",
            "layout": "normal",
            "mana_cost": "{5}{W}",
            "type_line": "Creature — Angel",
            "oracle_text": "Flying, double strike\nWhen this creature enters, you may attach any number of Auras and Equipment you control to it.\nOther creatures you control get +1/+1 for each Aura and Equipment attached to this creature.",
            "keywords": ["Flying", "Double strike"],
            "power": "3",
            "toughness": "6",
        }),
        serde_json::json!({
            "oracle_id": "2f24637d-8d8e-49de-b229-4cdb97595ed7",
            "name": "Beatrix, Loyal General",
            "layout": "normal",
            "mana_cost": "{4}{W}{W}",
            "type_line": "Legendary Creature — Human Soldier",
            "oracle_text": "Vigilance (Attacking doesn't cause this creature to tap.)\nAt the beginning of combat on your turn, you may attach any number of Equipment you control to target creature you control.",
            "keywords": ["Vigilance"],
            "power": "4",
            "toughness": "4",
        }),
    ] {
        let programs = lowered_card(printed(record));
        assert!(
            applies(&programs, ActionKind::PlayersObjectSelection)
                && applies(&programs, ActionKind::AttachObjects),
            "{programs:?}"
        );
    }
}

/// Resolute Strike pumps its target and then offers its controller one
/// Equipment. The engine admits that offer by the whole program, and lets the
/// controller decline the choice (rule 608.2d).
#[test]
fn a_conditional_offer_lets_the_controller_choose_the_equipment() {
    let programs = lowered_card(printed(serde_json::json!({
        "oracle_id": "563e9574-3f60-4558-88cb-aaf97caa7515",
        "name": "Resolute Strike",
        "layout": "normal",
        "mana_cost": "{W}",
        "type_line": "Instant",
        "oracle_text": "Target creature gets +2/+2 until end of turn. If it's a Warrior, you may attach an Equipment you control to it.",
        "keywords": [],
    })));
    let offer = programs
        .iter()
        .find_map(vizier_content_magic::optional_equipment_attachment::decode)
        .unwrap_or_else(|| panic!("{programs:?}"));
    assert_eq!(
        (offer.power, offer.toughness, offer.subtype, offer.untap),
        (2, 2, "Warrior", false)
    );
}

#[test]
fn a_second_attachment_decision_stays_refused() {
    for text in [
        "For each Aura and Equipment you control, you may attach it to a creature you control.",
        "{1}: Attach any number of Auras on the battlefield to this creature.",
    ] {
        refused("Creature — Soldier", "{1}", text);
    }
}

#[test]
fn a_counter_can_send_the_card_to_another_zone() {
    for zone in [
        "exile it instead of putting it into its owner's graveyard",
        "put it on top of its owner's library instead of into that player's graveyard",
        "put it into its owner's hand instead of into that player's graveyard",
    ] {
        let text = format!("Counter target spell. If that spell is countered this way, {zone}.");
        let programs = lowered("Instant", "{1}{U}", &text);
        assert!(
            applies(&programs, ActionKind::CounterStackObjectTo),
            "{text}: {programs:?}"
        );
    }
}

#[test]
fn several_copies_of_an_observed_spell_take_one_counted_action() {
    let programs = lowered(
        "Enchantment",
        "{3}{R}",
        "Whenever you cast an instant or sorcery spell, copy it for each creature you control. \
         You may choose new targets for the copies.",
    );
    let [program] = programs.as_slice() else {
        panic!("{programs:?}")
    };
    let [
        values @ ..,
        Operation::ApplyAction {
            kind: ActionKind::CopyStackObject,
            inputs,
            continuation_slot: Some(0),
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        panic!("{program:?}")
    };
    // No third input, so each copy may take new targets (rule 707.10).
    let [spell, count] = inputs.as_slice() else {
        panic!("{program:?}")
    };
    assert_eq!(program.parameters.first(), Some(spell), "{program:?}");
    assert!(
        values.iter().any(|operation| matches!(
            operation,
            Operation::Query { out, kind: vizier_rules::QueryKind::ObjectSetSize, .. }
                if out == count
        )),
        "{program:?}"
    );
    assert!(
        !values
            .iter()
            .any(|operation| matches!(operation, Operation::ApplyAction { .. })),
        "{program:?}"
    );
    // A non-waiting draw proposal after the copy now lowers, while a waiting
    // decision after the copy stays refused.
    let _ = lowered(
        "Enchantment",
        "{3}{R}",
        "Whenever you cast an instant or sorcery spell, copy it for each creature you control. \
         Draw a card.",
    );
    refused(
        "Enchantment",
        "{3}{R}",
        "Whenever you cast an instant or sorcery spell, copy it for each creature you control. \
         Scry 1.",
    );
}

#[test]
fn a_stack_operation_without_an_engine_part_stays_refused() {
    for text in [
        "Counter target spell. If that spell is countered this way, put that card on your choice \
         of the top or bottom of its owner's library instead of into that player's graveyard.",
        "Change the targets of target spell.",
    ] {
        refused("Instant", "{1}{U}", text);
    }
}

#[test]
fn a_named_number_of_counters_moves_in_any_frame() {
    for (type_line, text) in [
        (
            "Artifact",
            "{T}: Move a +1/+1 counter from this artifact onto target creature. Activate only as a sorcery.",
        ),
        (
            "Enchantment",
            "At the beginning of your upkeep, move a +1/+1 counter from this enchantment onto target creature.",
        ),
        (
            "Creature — Human",
            "{1}: Move a +1/+1 counter from target creature onto a second target creature.",
        ),
    ] {
        let programs = lowered(type_line, "{2}", text);
        assert!(applies(&programs, ActionKind::TransferCounters), "{text}");
    }
    let programs = lowered(
        "Sorcery",
        "{2}",
        "Move all +1/+1 counters from target creature onto another target creature.",
    );
    // The action takes a complete number, so "all" is counted first.
    assert!(applies(&programs, ActionKind::TransferCounters));
    assert!(operations(&programs).iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: vizier_rules::QueryKind::ObjectReferenceCounterCount,
            ..
        }
    )));
}

#[test]
fn a_counter_move_that_needs_a_decision_stays_refused() {
    for text in [
        "Move any number of +1/+1 counters from target creature onto another target creature.",
        "Move all +1/+1 counters from all creatures onto target creature.",
    ] {
        refused("Sorcery", "{2}", text);
    }
}

#[test]
fn the_counters_of_a_departed_creature_are_counted_by_kind() {
    let programs = lowered(
        "Creature — Human",
        "{1}{W}",
        "When this creature leaves the battlefield, put its +1/+1 counters on target creature you control.",
    );
    assert!(!applies(&programs, ActionKind::DuplicateDepartedCounters));
    assert!(operations(&programs).iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: vizier_rules::QueryKind::ObjectReferenceCounterCount,
            ..
        }
    )));
    refused(
        "Creature — Human",
        "{1}{W}",
        "{T}: For each kind of counter on target permanent, give that permanent another counter of that kind.",
    );
}

#[test]
fn counters_removed_after_a_placement_are_counted_again() {
    let programs = lowered(
        "Creature — Lizard",
        "{1}{U}",
        "{1}{U}: Put a charge counter on this creature. Then if there are five or more charge counters on it, remove all of them and draw a card.",
    );
    assert!(
        programs
            .iter()
            .any(vizier_rules::choice_prefix::reads_number_after_change)
    );
}

#[test]
fn two_zones_of_the_controller_move_in_one_batch() {
    for record in [
        serde_json::json!({
            "oracle_id": "efd31076-2bbe-4c65-9166-19ec0e832b57",
            "name": "Harness Infinity",
            "layout": "normal",
            "mana_cost": "{1}{B}{B}{B}{G}{G}{G}",
            "type_line": "Instant",
            "oracle_text": "Exchange your hand and graveyard.\nExile Harness Infinity.",
            "keywords": [],
        }),
        serde_json::json!({
            "oracle_id": "82e36ba9-9652-4594-8660-86c766b47709",
            "name": "Morality Shift",
            "layout": "normal",
            "mana_cost": "{5}{B}{B}",
            "type_line": "Sorcery",
            "oracle_text": "Exchange your graveyard and library. Then shuffle your library.",
            "keywords": [],
        }),
    ] {
        let programs = lowered_card(printed(record));
        assert!(
            operations(&programs).iter().any(|op| matches!(
                op,
                Operation::Simultaneous { operations, .. } if operations.len() > 1
            )),
            "{programs:?}"
        );
    }
}

#[test]
fn an_exchange_without_an_engine_form_stays_refused() {
    for (type_line, text) in [
        (
            "Sorcery",
            "Exchange control of target noncreature spell and target creature.",
        ),
        (
            "Creature — Treefolk",
            "{T}: Exchange your life total with this creature's toughness.",
        ),
    ] {
        refused(type_line, "{1}", text);
    }
}

#[test]
fn an_entry_trigger_gives_its_source_to_a_chosen_opponent() {
    let programs = lowered(
        "Artifact Creature — Horse",
        "{4}",
        "When this creature enters, an opponent gains control of it.",
    );
    assert!(
        programs.contains(&vizier_content_magic::opponent_control_program::program()),
        "{programs:?}"
    );
}

/// The activation's own restriction is also the one that its resolution
/// carries. A second copy makes the catalog invalid.
#[test]
fn a_stack_ability_carries_one_copy_of_its_mana_restriction() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "38de7183-81ef-4a79-b231-7195ba89a281",
        "name": "Jetfire, Ingenious Scientist // Jetfire, Air Guardian",
        "layout": "transform",
        "keywords": ["Flying", "Adapt", "Living metal", "Convert", "More Than Meets the Eye"],
        "card_faces": [
            {"name": "Jetfire, Ingenious Scientist", "mana_cost": "{4}{U}", "type_line": "Legendary Artifact Creature — Robot", "power": "3", "toughness": "4", "oracle_text": "More Than Meets the Eye {3}{U} (You may cast this card converted for {3}{U}.)\nFlying\nRemove one or more +1/+1 counters from among artifacts you control: Target player adds that much {C}. This mana can't be spent to cast nonartifact spells. Convert Jetfire."},
            {"name": "Jetfire, Air Guardian", "type_line": "Legendary Artifact — Vehicle", "power": "3", "toughness": "4", "oracle_text": "Living metal (During your turn, this Vehicle is also a creature.)\nFlying\n{U}{U}{U}: Convert Jetfire, then adapt 3. (If it has no +1/+1 counters on it, put three +1/+1 counters on it.)"}
        ]
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            vizier_content_magic::counter_mana_convert_program::decode(&ability.program).is_some()
        })
        .expect("counter mana for the target player");
    let restrictions = &ability.spec.resolution_mana_spend_restrictions;
    assert_eq!(restrictions.len(), 1, "{restrictions:?}");
    assert_eq!(
        &ability
            .spec
            .activation
            .as_ref()
            .unwrap()
            .mana_spend_restrictions,
        restrictions
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

/// Payment records that a spell is kicked and that a cost has {X}, and each
/// gathering step of a program holds its own set.
#[test]
fn a_recorded_payment_fact_and_a_second_gathered_set_lower() {
    for (type_line, mana_cost, text) in [
        (
            "Artifact",
            "{1}",
            "{T}: Add {G}{G}. Spend this mana only to cast kicked spells.",
        ),
        (
            "Artifact",
            "{1}",
            "{T}: Add {C}{C}. Spend this mana only on costs that contain {X}.",
        ),
        (
            "Sorcery",
            "{1}",
            "Each opponent sacrifices half the creatures they control of their choice, rounded up. Each opponent sacrifices half the lands they control of their choice, rounded up.",
        ),
    ] {
        lowered(type_line, mana_cost, text);
    }
}
