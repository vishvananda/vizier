//! Rules of an object beside many unrelated permanents: the legend rule, the
//! cleanup step, an evasion permission and an untap permission.
use super::MagicEngine;
use super::test_support::crowded_engine;
use crate::CardPack;
use crate::state::ZoneKind;
use vizier_core::{MatchId, ObjectId, PlayerId};

const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000006500","name":"Generic Gallery","layout":"normal","type_line":"Artifact","oracle_text":"The \"legend rule\" doesn't apply to creatures you control.","keywords":[]}
{"oracle_id":"00000000-0000-4000-8000-000000006501","name":"Generic Legend","layout":"normal","type_line":"Legendary Creature","power":"2","toughness":"2","oracle_text":"","keywords":[]}
{"oracle_id":"00000000-0000-4000-8000-000000006502","name":"Generic Bystander","layout":"normal","type_line":"Creature","power":"1","toughness":"1","oracle_text":"","keywords":[]}
{"oracle_id":"00000000-0000-4000-8000-000000006503","name":"Generic Stain","layout":"normal","type_line":"Artifact","oracle_text":"Damage isn't removed from creatures during cleanup steps.","keywords":[]}
{"oracle_id":"00000000-0000-4000-8000-000000006504","name":"Generic Shade","layout":"normal","type_line":"Creature","power":"1","toughness":"1","oracle_text":"Shadow","keywords":["Shadow"]}
{"oracle_id":"00000000-0000-4000-8000-000000006505","name":"Generic Wall","layout":"normal","type_line":"Creature","power":"0","toughness":"4","oracle_text":"This creature can block creatures with shadow as though they didn't have shadow.","keywords":[]}
{"oracle_id":"00000000-0000-4000-8000-000000006506","name":"Generic Muse","layout":"normal","type_line":"Artifact","oracle_text":"Untap this artifact during each other player's untap step.","keywords":[]}
{"oracle_id":"00000000-0000-4000-8000-000000006507","name":"Generic Passage","layout":"normal","type_line":"Enchantment","oracle_text":"Creatures with flying can't block creatures you control.","keywords":[]}
{"oracle_id":"00000000-0000-4000-8000-000000006508","name":"Generic Flyer","layout":"normal","type_line":"Creature","power":"1","toughness":"1","oracle_text":"Flying","keywords":["Flying"]}
{"oracle_id":"00000000-0000-4000-8000-000000006509","name":"Generic Handler","layout":"normal","type_line":"Creature","power":"1","toughness":"1","oracle_text":"This creature can't block creatures with power greater than this creature's power.","keywords":[]}
{"oracle_id":"00000000-0000-4000-8000-000000006510","name":"Generic Lure","layout":"normal","type_line":"Creature","power":"2","toughness":"2","oracle_text":"All Walls able to block this creature do so.","keywords":[]}
{"oracle_id":"00000000-0000-4000-8000-000000006511","name":"Generic Herald","layout":"normal","type_line":"Creature","power":"2","toughness":"2","oracle_text":"As long as this creature is attacking, it has first strike and must be blocked by a Wall if able.","keywords":[]}
{"oracle_id":"00000000-0000-4000-8000-000000006512","name":"Generic Rampart","layout":"normal","type_line":"Creature — Wall","power":"0","toughness":"4","oracle_text":"","keywords":[]}
{"oracle_id":"00000000-0000-4000-8000-000000006513","name":"Generic Brawler","layout":"normal","type_line":"Creature","power":"4","toughness":"4","oracle_text":"This creature can't block if you control an untapped land.","keywords":[]}
{"oracle_id":"00000000-0000-4000-8000-000000006514","name":"Generic Waste","layout":"normal","type_line":"Land","oracle_text":"{T}: Add {C}.","keywords":[],"produced_mana":["C"]}
{"oracle_id":"00000000-0000-4000-8000-000000006515","name":"Generic Raider","layout":"normal","type_line":"Creature","power":"2","toughness":"2","oracle_text":"Haste\nThis creature can't attack unless defending player controls a snow land.\nThis creature can't attack unless defending player controls a creature with flying.\nThis creature can't attack unless defending player controls a blue permanent.\nThis creature can't attack unless defending player controls an enchantment or an enchanted permanent.\nThis creature can't attack if defending player controls an untapped creature with power 2 or less.","keywords":["Haste"]}
{"oracle_id":"00000000-0000-4000-8000-000000006516","name":"Generic Shelf","layout":"normal","type_line":"Snow Land","oracle_text":"{T}: Add {C}.","keywords":[],"produced_mana":["C"]}
{"oracle_id":"00000000-0000-4000-8000-000000006517","name":"Generic Sprite","layout":"normal","mana_cost":"{U}","type_line":"Enchantment Creature","power":"4","toughness":"4","oracle_text":"Flying","keywords":["Flying"]}"#;

/// Two legendary creatures with one name, the named permanents and 1,000
/// unrelated creatures.
fn board(named: &[&str]) -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let group = |name: &str, count| {
        let definition = pack.id_for_name(name).unwrap();
        (definition, ZoneKind::Battlefield, count)
    };
    // Each move checks state-based actions, so a rule that exempts the
    // legendary creatures arrives before them.
    let mut groups: Vec<_> = named.iter().map(|name| group(name, 1)).collect();
    groups.extend([
        group("Generic Legend", 2),
        group("Generic Bystander", 1_000),
    ]);
    crowded_engine(MatchId([66; 16]), pack, &groups)
}

fn named(engine: &MagicEngine, name: &str) -> ObjectId {
    let definition = engine.pack.id_for_name(name).unwrap();
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(definition))
        .unwrap()
}

/// Rule 704.5j, beside a rule that the legend rule does not apply.
#[test]
fn an_exemption_leaves_its_permanents_out_of_the_legend_rule() {
    for (extra, groups) in [(&[][..], 1), (&["Generic Gallery"][..], 0)] {
        let engine = board(extra);
        let found = super::legend_rule::groups(
            &engine.state,
            &engine.pack,
            &engine.characteristic_rules,
            false,
        )
        .unwrap();
        assert_eq!(found.len(), groups, "{extra:?}");
    }
}

/// Rule 514.2, beside a rule that damage stays.
#[test]
fn an_exemption_keeps_damage_through_the_cleanup_step() {
    for (extra, keeps) in [(&[][..], false), (&["Generic Stain"][..], true)] {
        let engine = board(extra);
        let creature = named(&engine, "Generic Legend");
        assert_eq!(engine.keeps_damage(creature), keeps, "{extra:?}");
    }
}

/// Rules 702.28b and 609.4.
#[test]
fn a_permission_sets_shadow_aside_for_its_blocker_alone() {
    let engine = board(&["Generic Shade", "Generic Wall"]);
    let shade = named(&engine, "Generic Shade");
    assert!(engine.can_block_attacker(named(&engine, "Generic Wall"), shade));
    assert!(!engine.can_block_attacker(named(&engine, "Generic Bystander"), shade));
}

/// Rule 502.3: a permission untaps a permanent of a player whose step it is
/// not, and no other permanent of that player.
#[test]
fn an_untap_permission_binds_its_own_permanents() {
    let engine = board(&["Generic Muse"]);
    let restrictions = engine.live_static_restrictions().unwrap();
    for (name, shares) in [("Generic Muse", true), ("Generic Bystander", false)] {
        let found = super::prohibition::untaps_in_other_steps(
            engine.rules_query(),
            &restrictions,
            named(&engine, name),
        )
        .unwrap();
        assert_eq!(found, shares, "{name}");
    }
}

/// Rule 509.1b: a block rule that compares the attacker with the source of
/// the rule, by its controller or by its current power.
#[test]
fn a_block_rule_reads_its_source_for_each_pair() {
    let engine = board(&["Generic Passage", "Generic Flyer", "Generic Handler"]);
    let attacker = named(&engine, "Generic Bystander");
    let large = named(&engine, "Generic Legend");
    assert!(!engine.can_block_attacker(named(&engine, "Generic Flyer"), attacker));
    assert!(engine.can_block_attacker(named(&engine, "Generic Legend"), attacker));
    let handler = named(&engine, "Generic Handler");
    assert!(engine.can_block_attacker(handler, attacker));
    assert!(!engine.can_block_attacker(handler, large));
}

/// Rule 509.1c: a requirement about described creatures counts for those
/// creatures alone, and the conditional one only while its creature attacks.
#[test]
fn a_described_block_requirement_counts_the_described_blockers() {
    // The exemption keeps the two legendary creatures without a choice.
    let mut engine = board(&[
        "Generic Gallery",
        "Generic Lure",
        "Generic Herald",
        "Generic Rampart",
    ]);
    let [lure, herald, wall, other] = [
        "Generic Lure",
        "Generic Herald",
        "Generic Rampart",
        "Generic Bystander",
    ]
    .map(|name| named(&engine, name));
    let count = |engine: &MagicEngine, blocker, attacker| {
        (
            super::forced_blocking::requirement_count(engine, blocker, &[attacker]),
            super::forced_blocking::described_one_count(engine, blocker, &[attacker]),
        )
    };
    assert_eq!(count(&engine, wall, lure), (1, 0));
    assert_eq!(count(&engine, other, lure), (0, 0));
    assert_eq!(count(&engine, wall, herald), (0, 0));
    let mut driver = super::test_support::Driver::new();
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        super::MagicCommand::DeclareAttackers {
            attackers: vec![herald],
            defender: PlayerId(2),
            attacker_defenders: Vec::new(),
            bands: Vec::new(),
        },
    );
    assert_eq!(count(&engine, wall, herald), (0, 1));
    assert_eq!(count(&engine, other, herald), (0, 0));
}

/// Rule 509.1b: a block rule that tests the permanents of a player reads them
/// for each declared pair.
#[test]
fn a_player_combat_rule_counts_the_permanents_of_its_player() {
    for (extra, blocks) in [
        (&["Generic Brawler"][..], true),
        (&["Generic Brawler", "Generic Waste"][..], false),
    ] {
        let engine = board(extra);
        let found = engine.can_block_attacker(
            named(&engine, "Generic Brawler"),
            named(&engine, "Generic Bystander"),
        );
        assert_eq!(found, blocks, "{extra:?}");
    }
}

/// Gives the second player the named permanent.
fn give_to_defender(engine: &mut MagicEngine, name: &str, command: u64) {
    let card = named(engine, name);
    let owner = Some(PlayerId(1));
    super::test_support::move_batch_to_zone(
        engine,
        &[card],
        ZoneKind::Hand,
        owner,
        crate::state::ObjectRole::ZoneCard,
        command,
    );
    let held = *engine
        .objects_in(engine.location(ZoneKind::Hand, owner))
        .last()
        .unwrap();
    let role = super::test_support::settled_permanent(engine, PlayerId(2));
    super::test_support::move_batch_to_zone(
        engine,
        &[held],
        ZoneKind::Battlefield,
        None,
        role,
        command + 1,
    );
}

/// Rule 508.1c: 20 attackers read five rules about the defending player
/// beside 1,000 permanents, with one pass over them for each rule.
#[test]
fn the_pairs_of_a_declaration_share_the_count_of_each_player_rule() {
    let mut permanents = vec!["Generic Raider"; 20];
    permanents.extend(["Generic Shelf", "Generic Sprite"]);
    let mut engine = board(&permanents);
    give_to_defender(&mut engine, "Generic Shelf", 990_000);
    give_to_defender(&mut engine, "Generic Sprite", 990_010);
    let definition = engine.pack.id_for_name("Generic Raider").unwrap();
    let attackers = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| engine.card_definition(*object) == Some(definition))
        .collect::<Vec<_>>();
    assert_eq!(attackers.len(), 20);
    let before = super::combat_player_rule::PASSES.get();
    for attacker in attackers {
        assert!(engine.can_attack_target(
            attacker,
            PlayerId(1),
            &crate::state::DefenderRef::Player(PlayerId(2)),
        ));
    }
    assert_eq!(super::combat_player_rule::PASSES.get() - before, 5);
}

/// Rules 508.4 and 608.2h: beside 1,000 permanents, one attacker answers for
/// what it attacks during combat and keeps that answer after combat.
#[test]
fn an_attacker_keeps_what_it_attacked_beside_many_permanents() {
    use super::test_support::{self, BEARS};
    use crate::state::{ObjectReference, PhaseKind, PriorityState, TargetRef};
    // A pack records what a creature attacks when one of its programs reads it.
    let reader = r#"{"oracle_id":"00000000-0000-4000-8000-000000006516","name":"Generic Witness","layout":"normal","type_line":"Enchantment","oracle_text":"Whenever a creature attacks, this enchantment deals 1 damage to the player or planeswalker it's attacking.","keywords":[]}"#;
    let cards = format!("{}\n{reader}", test_support::CARDS.trim_end());
    let (mut engine, _, mut driver, creatures, _) =
        test_support::setup_battlefield(MatchId([67; 16]), &cards, &[BEARS; 1_001], &[]);
    let attacker = ObjectReference::Live(creatures[0]);
    let recipient = |engine: &MagicEngine| {
        super::player_relations::attacked_recipient(engine.rules_query(), &attacker)
    };
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        super::MagicCommand::DeclareAttackers {
            attackers: vec![creatures[0]],
            defender: PlayerId(2),
            attacker_defenders: Vec::new(),
            bands: Vec::new(),
        },
    );
    let defender = TargetRef::Player(PlayerId(2));
    assert!(matches!(
        recipient(&engine),
        super::evaluator::RuntimeLookup::Present(found) if found == defender
    ));
    while engine.active_flow().turn.phase != PhaseKind::PostcombatMain {
        // Player 2 has no creature and declares no block.
        if matches!(engine.active_flow().priority, PriorityState::Unavailable) {
            driver.commit(
                &mut engine,
                PlayerId(2),
                super::MagicCommand::DeclareBlockers { blocks: Vec::new() },
            );
        } else {
            driver.pass_window(&mut engine);
        }
    }
    assert!(matches!(
        recipient(&engine),
        super::evaluator::RuntimeLookup::Present(found) if found == defender
    ));
}

const CAP_CARDS: &str = r#"{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","produced_mana":["G"]}
{"oracle_id":"14c8f55d-d177-4c25-a931-ebeb9e6062a0","name":"Generic Bear","layout":"normal","type_line":"Creature","power":"2","toughness":"2","oracle_text":"","keywords":[]}
{"oracle_id":"00000000-0000-4000-8000-000000006520","name":"Generic Crawl","layout":"normal","type_line":"Artifact","oracle_text":"No more than two creatures can attack you each combat.","keywords":[]}"#;

/// Rule 508.1c: a limit on the attackers of a player, beside 1,000 creatures
/// that could attack.
#[test]
fn a_limit_on_attackers_rejects_the_declaration_that_passes_it() {
    use super::test_support::{self, BEARS};
    const CRAWL: &str = "00000000-0000-4000-8000-000000006520";
    let (mut engine, _, mut driver, creatures, _) =
        test_support::setup_battlefield(MatchId([68; 16]), CAP_CARDS, &[BEARS; 1_001], &[CRAWL]);
    driver.enter_attack_declaration(&mut engine);
    let attack = |count: usize| super::MagicCommand::DeclareAttackers {
        attackers: creatures[..count].to_vec(),
        defender: PlayerId(2),
        attacker_defenders: Vec::new(),
        bands: Vec::new(),
    };
    let (_, preview) = preview(&engine, 1, crate::VisibleActionKind::DeclareAttackers);
    assert_eq!(
        preview.limits.attackers,
        [crate::VisibleAttackLimit {
            defender: Some(crate::VisibleDefender::Player(PlayerId(2))),
            most: 2,
        }]
    );
    driver.rejected(
        &mut engine,
        PlayerId(1),
        attack(3),
        super::CommandRejection::IllegalAttacker,
    );
    driver.commit(&mut engine, PlayerId(1), attack(2));
}

const ARBITER_CARDS: &str = r#"{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","produced_mana":["G"]}
{"oracle_id":"14c8f55d-d177-4c25-a931-ebeb9e6062a0","name":"Generic Bear","layout":"normal","type_line":"Creature","power":"2","toughness":"2","oracle_text":"","keywords":[]}
{"oracle_id":"00000000-0000-4000-8000-000000006521","name":"Generic Arbiter","layout":"normal","type_line":"Artifact","oracle_text":"No more than one creature can attack each combat.\nNo more than one creature can block each combat.","keywords":[]}"#;

/// Rules 508.1c and 509.1b: a limit on each declaration, beside 1,000
/// creatures that could attack and 1,000 that could block.
#[test]
fn a_limit_on_declarations_rejects_a_second_attacker_and_blocker() {
    use super::test_support::{self, BEARS};
    const ARBITER: &str = "00000000-0000-4000-8000-000000006521";
    let mut second = vec![BEARS; 1_000];
    second.push(ARBITER);
    let (mut engine, _, mut driver, creatures, others) =
        test_support::setup_battlefield(MatchId([69; 16]), ARBITER_CARDS, &[BEARS; 1_000], &second);
    driver.enter_attack_declaration(&mut engine);
    let attack = |count: usize| super::MagicCommand::DeclareAttackers {
        attackers: creatures[..count].to_vec(),
        defender: PlayerId(2),
        attacker_defenders: Vec::new(),
        bands: Vec::new(),
    };
    let (_, offered) = preview(&engine, 1, crate::VisibleActionKind::DeclareAttackers);
    assert_eq!(
        offered.limits.attackers,
        [crate::VisibleAttackLimit {
            defender: None,
            most: 1,
        }]
    );
    driver.rejected(
        &mut engine,
        PlayerId(1),
        attack(2),
        super::CommandRejection::IllegalAttacker,
    );
    driver.commit(&mut engine, PlayerId(1), attack(1));
    while !matches!(
        engine.active_flow().priority,
        crate::state::PriorityState::Unavailable
    ) {
        driver.pass_window(&mut engine);
    }
    let block = |count: usize| super::MagicCommand::DeclareBlockers {
        blocks: others[..count]
            .iter()
            .map(|blocker| super::BlockAssignment {
                blocker: *blocker,
                attacker: creatures[0],
            })
            .collect(),
    };
    let (_, offered) = preview(&engine, 2, crate::VisibleActionKind::DeclareBlockers);
    assert_eq!(offered.limits.blockers, Some(1));
    driver.rejected(
        &mut engine,
        PlayerId(2),
        block(2),
        super::CommandRejection::IllegalBlocker,
    );
    driver.commit(&mut engine, PlayerId(2), block(1));
}

fn preview(
    engine: &MagicEngine,
    viewer: u32,
    kind: crate::VisibleActionKind,
) -> (crate::ViewerProjection, crate::VisibleActionPreview) {
    let mut projection = crate::ViewerProjection::new(PlayerId(viewer), 1);
    let view = engine.project_with(&mut projection);
    let preview = view
        .actions
        .into_iter()
        .find(|action| action.kind == kind)
        .and_then(|action| action.preview)
        .expect("public declaration preview");
    (projection, preview)
}

const ZEALOT_CARDS: &str = r#"{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","produced_mana":["G"]}
{"oracle_id":"00000000-0000-4000-8000-000000006522","name":"Generic Zealot","layout":"normal","type_line":"Creature","power":"2","toughness":"2","oracle_text":"This creature attacks each combat if able.","keywords":[]}
{"oracle_id":"00000000-0000-4000-8000-000000006521","name":"Generic Arbiter","layout":"normal","type_line":"Artifact","oracle_text":"No more than one creature can attack each combat.","keywords":[]}"#;

/// Rule 508.1d: two creatures that must attack compete for one place. Neither
/// must attack, but the declaration must obey one of the requirements.
#[test]
fn a_limited_attack_states_how_many_requirements_it_must_obey() {
    use super::test_support;
    const ZEALOT: &str = "00000000-0000-4000-8000-000000006522";
    const ARBITER: &str = "00000000-0000-4000-8000-000000006521";
    let (mut engine, _, mut driver, creatures, _) = test_support::setup_battlefield(
        MatchId([70; 16]),
        ZEALOT_CARDS,
        &[ZEALOT, ZEALOT],
        &[ARBITER],
    );
    driver.enter_attack_declaration(&mut engine);
    let (projection, offered) = preview(&engine, 1, crate::VisibleActionKind::DeclareAttackers);
    assert_eq!(offered.limits.attack_requirements, 1);
    assert!(offered.attacks.iter().all(|option| !option.required));
    assert!(!offered.admits_attack(&[]));
    let handle = |place: usize| {
        offered
            .attacks
            .iter()
            .find(|option| projection.resolve(option.attacker) == Some(creatures[place]))
            .expect("offered attacker")
            .attacker
    };
    let player = crate::VisibleDefender::Player(PlayerId(2));
    assert!(offered.admits_attack(&[(handle(0), player)]));
    assert!(!offered.admits_attack(&[(handle(0), player), (handle(1), player)]));
    driver.rejected(
        &mut engine,
        PlayerId(1),
        super::MagicCommand::DeclareAttackers {
            attackers: Vec::new(),
            defender: PlayerId(2),
            attacker_defenders: Vec::new(),
            bands: Vec::new(),
        },
        super::CommandRejection::IllegalAttacker,
    );
}
