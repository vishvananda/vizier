//! Recipient impact: new trigger subject/capture and static contribution shapes are owned by
//! vizier-content-magic and the Magic compiler/runtime. These native cases cover both participants,
//! scalar attachment decisions, discard payment, source sacrifice, and cleanup expiration.
//! `PlayerView` admission is unverified on this pre-cutover base.
//!
//! Attached-damage packet impact: vizier-content-magic owns the two damage subjects
//! and the attached combat program; vizier-rules owns `AssignsNoCombatDamage`;
//! vizier-magic owns capture binding, damage provenance, and assignment filtering.
//! The `attached_damage_received_sacrifice` and `attached_combat_damage_sacrifice_*`
//! cases pair received/dealt and combat/noncombat boundaries; `attached_entry_power_damage_*`
//! covers current power and both departure boundaries; `attached_blocked_power_damage_*`
//! pairs acceptance with decline. Native replay is checked at every action.
//! Recipient admission, wire round trips and independent-root proof remain unverified
//! on this checkout; these observations do not claim `PlayerView` certification.
use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, observe, parse_input, serialize_observation,
};

macro_rules! fixture {
    ($name:literal) => {
        (
            include_str!(concat!(
                "../../../compliance/cases/foundation/05-effects/",
                $name,
                ".mtg"
            )),
            include_str!(concat!(
                "../../../compliance/cases/foundation/05-effects/",
                $name,
                ".check"
            )),
        )
    };
}
fn run(source: &str, legal: bool) -> ExecutedFixture {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
            "Fledgling Mawcor",
            "Sleep Magic",
            "Burst of Energy",
        ])
        .unwrap()
    });
    let parsed = parse_input(source, "attachment-foundation.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input)
        .unwrap_or_else(|error| panic!("{error}\n{source}"));
    assert_eq!(
        result.report.category,
        if legal {
            CaseCategory::Legal
        } else {
            CaseCategory::Illegal
        },
        "{:?}\n{source}",
        result.report
    );
    assert_eq!(
        result.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        result.report
    );
    if legal {
        assert!(result.report.replay_checked);
    }
    result
}
fn pair((source, checks): (&str, &str)) {
    let result = run(source, checks.starts_with("legal;"));
    let parsed = parse_input(source, "attachment-foundation.mtg").unwrap();
    let pack = result.fixture.engine.card_pack();
    let input = elaborate_input(parsed, pack).unwrap();
    let observation = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
    for fact in checks.lines().skip(1).filter(|line| !line.is_empty()) {
        assert!(
            observation.lines().any(|actual| actual == fact),
            "missing {fact}\n{observation}"
        );
    }
}
pub(crate) fn land_replacement_sacrifice_duration_and_instances() {
    for case in [
        fixture!("aura-land"),
        fixture!("aura-land-sacrifice-expiration"),
        fixture!("aura-land-multiple"),
    ] {
        pair(case);
    }
}
pub(crate) fn granted_upkeep_discard_and_enchant_domain() {
    pair(fixture!("aura-upkeep"));
    pair(fixture!("aura-upkeep-white"));
    pair(fixture!("aura-upkeep-rejects-blue"));
}
pub(crate) fn player_truce_step_and_bidirectional_combat() {
    for case in [
        fixture!("aura-player-truce"),
        fixture!("aura-player-truce-planeswalker-forward"),
        fixture!("aura-player-truce-planeswalker-reverse"),
        fixture!("aura-player-truce-rejects-self"),
    ] {
        pair(case);
    }
}
pub(crate) fn player_rivalry_capture_optional_choice_and_planeswalker_exclusion() {
    for case in [
        fixture!("aura-player-rivalry"),
        fixture!("aura-player-rivalry-decline"),
        fixture!("aura-player-rivalry-planeswalker"),
    ] {
        pair(case);
    }
}

pub(crate) fn draw_and_life_instructions_preserve_rules_order() {
    use vizier_magic::state::MagicEventKind;
    let source = fixture!("aura-player-rivalry").0;
    let source = format!(
        "{}actions {{ A cast $aura targeting B; A attack [$a_attacker] at B; }}",
        source.split_once("actions {").unwrap().0
    );
    let result = run(&source, true);
    let sequence = result
        .fixture
        .engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| match &event.kind {
            MagicEventKind::LifeChanged { player, .. } => Some(("life", player.0)),
            MagicEventKind::CardsDrawn { player, .. } => Some(("draw", player.0)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(sequence, [("life", 2), ("draw", 1), ("life", 1)]);

    let source = fixture!("aura-player-truce").0;
    let source = format!(
        "{}actions {{ A cast $aura targeting B; A attack [] at B; B attack [] at A; B pass priority; A pass priority; B pass priority; A pass priority; }}",
        source.split_once("actions {").unwrap().0
    );
    let result = run(&source, true);
    let draws = result
        .fixture
        .engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| match &event.kind {
            MagicEventKind::CardsDrawn { player, .. } => Some(player.0),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(draws, [2, 2, 1]);
}

#[test]
fn captured_attached_player_payoff_survives_source_departure() {
    let accepted = run(fixture!("attached-blocked-power-damage-accepted").0, true);
    let combat_damage = accepted
        .fixture
        .engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| match &event.kind {
            vizier_magic::state::MagicEventKind::DamageDealt(damage) => Some(damage),
            _ => None,
        })
        .filter(|damage| {
            damage
                .assignments
                .iter()
                .any(|assignment| assignment.combat)
        })
        .collect::<Vec<_>>();
    assert_eq!(combat_damage.len(), 1);
    assert_eq!(
        combat_damage[0].assignments.len(),
        1,
        "the host assigns no damage, rather than having assigned damage prevented"
    );
    assert!(combat_damage[0].prevention.is_empty());
    pair(fixture!("attached-blocked-power-damage-accepted"));
    pair(fixture!("attached-entry-power-damage-host-departure"));
    pair(fixture!("attached-entry-power-damage-host-reenters"));
    pair(fixture!("attached-blocked-power-damage-declined"));
    pair(fixture!("attached-combat-damage-sacrifice-scope"));
    pair(fixture!("attached-combat-damage-sacrifice-opposing-host"));
    pair(fixture!("attached-damage-received-sacrifice"));
    pair(fixture!("attached-entry-power-damage-provenance"));
    pair(fixture!("attached-entry-power-damage-aura-departure"));
    pair(fixture!("aura-player-payoff-source-departure"));
    crate::player_view_retained_cost_tests::compare_cases(&[
        (
            "foundation/05-effects/attached-entry-power-damage-host-departure",
            0,
        ),
        (
            "foundation/05-effects/attached-entry-power-damage-host-reenters",
            0,
        ),
        (
            "foundation/05-effects/attached-entry-power-damage-aura-departure",
            0,
        ),
        (
            "foundation/05-effects/attached-blocked-power-damage-accepted",
            0,
        ),
    ]);
}

#[test]
fn original_intrinsic_indestructible_land_aura_remains_paired() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "aura-land-sacrifice-expiration",
        include_bytes!("testdata/aura-land-sacrifice-expiration-original.mtg"),
        include_str!("testdata/aura-land-sacrifice-expiration-original.check"),
    )]);
}
