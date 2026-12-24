use super::super::{AbilityActivation, in_flight::InFlightSubject};
use super::*;
use crate::state::StackChoices;

const OPPORTUNITY_CARDS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/autotap-opportunities.jsonl"
));

fn engine(board: &[&str], hand: &[&str]) -> MagicEngine {
    let pack = CardPack::from_json_lines(OPPORTUNITY_CARDS).expect("opportunity cards");
    let deck = board
        .iter()
        .chain(hand)
        .map(|name| pack.id_for_name(name).expect(name))
        .collect::<Vec<_>>();
    let other = pack.id_for_name("Island").unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"autotap-options1"),
        [31; 32],
        pack,
        [
            (PlayerId(1), deck.clone()),
            (PlayerId(2), vec![other; deck.len()]),
        ],
        deck.len(),
    )
    .expect("engine");
    for name in board {
        let object = named(&engine, ZoneKind::Hand, name);
        super::instance_isolation::move_card(&mut engine, object, ZoneKind::Battlefield);
    }
    engine
}

fn named(engine: &MagicEngine, zone: ZoneKind, name: &str) -> ObjectId {
    let definition = engine.pack.id_for_name(name).expect(name);
    let owner = (zone == ZoneKind::Hand).then_some(PlayerId(1));
    *engine
        .objects_in(engine.location(zone, owner))
        .iter()
        .find(|object| engine.card_definition(**object) == Some(definition))
        .expect(name)
}

fn cast(engine: &MagicEngine, name: &str) -> InFlightSubject {
    InFlightSubject::Cast(named(engine, ZoneKind::Hand, name))
}

fn activate(engine: &MagicEngine, name: &str) -> InFlightSubject {
    let source = named(engine, ZoneKind::Battlefield, name);
    let (ability_ordinal, _) = engine.effective_activated_abilities(source).unwrap()[0];
    InFlightSubject::ActivatedAbility(AbilityActivation {
        source,
        ability_ordinal,
    })
}

fn plan(engine: &MagicEngine, subject: InFlightSubject) -> Vec<ManaAbilityActivation> {
    let requirements = engine
        .requirements_for_subject(subject, &StackChoices::default())
        .unwrap();
    engine
        .auto_pay_plan_for_subject_with_selected(PlayerId(1), subject, &requirements, &[])
        .expect("automatic payment")
}

fn spent(engine: &MagicEngine, plan: &[ManaAbilityActivation], name: &str) -> usize {
    let definition = engine.pack.id_for_name(name).unwrap();
    plan.iter()
        .filter(|activation| engine.card_definition(activation.source) == Some(definition))
        .count()
}

#[test]
fn autotap_scimitar_preserves_both_hand_colors_and_commits_the_suggestion() {
    let mut engine = engine(
        &[
            "Island",
            "Island",
            "Island",
            "Plains",
            "Plains",
            "Plains",
            "Jayemdae Tome",
        ],
        &["Dancing Scimitar", "Swords to Plowshares", "Reconstruction"],
    );
    let subject = cast(&engine, "Dancing Scimitar");
    let expected = plan(&engine, subject);
    assert_eq!(spent(&engine, &expected, "Island"), 2);
    assert_eq!(spent(&engine, &expected, "Plains"), 2);
    let InFlightSubject::Cast(object) = subject else {
        unreachable!()
    };
    let MagicOutcome::SuspendedPayment(payment) = engine.submit(
        meta(&engine, PlayerId(1), 100),
        MagicCommand::CastSpell { object },
    ) else {
        panic!("payment decision")
    };
    let mut projection = ViewerProjection::new(PlayerId(1), 1);
    let view = engine.project_with(&mut projection);
    assert_eq!(
        view.payment.unwrap().suggested_sources,
        expected
            .iter()
            .map(|activation| projection.handle(activation.source))
            .collect::<Vec<_>>()
    );
    committed(&engine.submit(
        meta(&engine, PlayerId(1), 100),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    ));
    for activation in expected {
        assert!(
            matches!(&engine.state.objects().get(activation.source).unwrap().role,
            ObjectRole::Permanent(permanent) if permanent.tapped)
        );
    }
}

#[test]
fn autotap_rod_preserves_double_blue_and_x_counterspell() {
    let engine = engine(
        &[
            "Island",
            "Island",
            "Plains",
            "Plains",
            "Plains",
            "Rod of Ruin",
        ],
        &["Counterspell", "Power Sink"],
    );
    let plan = plan(&engine, activate(&engine, "Rod of Ruin"));
    assert_eq!(spent(&engine, &plan, "Island"), 0);
    assert_eq!(spent(&engine, &plan, "Plains"), 3);
}

#[test]
fn autotap_preserves_mana_for_permanent_abilities_without_spells_in_hand() {
    let engine = engine(
        &[
            "Island",
            "Plains",
            "Plains",
            "Plains",
            "Rod of Ruin",
            "Blue Device",
        ],
        &[],
    );
    let plan = plan(&engine, activate(&engine, "Rod of Ruin"));
    assert_eq!(spent(&engine, &plan, "Island"), 0);
    assert_eq!(spent(&engine, &plan, "Plains"), 3);
}

#[test]
fn autotap_counts_abilities_and_spells_together() {
    let engine = engine(
        &["Island", "Plains", "Blue Device", "Second Blue Device"],
        &["Small Artifact", "Swords to Plowshares"],
    );
    let plan = plan(&engine, cast(&engine, "Small Artifact"));
    assert_eq!(
        spent(&engine, &plan, "Island"),
        0,
        "two abilities beat one spell"
    );
    assert_eq!(spent(&engine, &plan, "Plains"), 1);
}

#[test]
fn autotap_keeps_the_ability_source_itself_untapped() {
    let engine = engine(&["Useful Island", "Island", "Island"], &["Small Artifact"]);
    let plan = plan(&engine, cast(&engine, "Small Artifact"));
    assert_eq!(spent(&engine, &plan, "Useful Island"), 0);
    assert_eq!(spent(&engine, &plan, "Island"), 1);
}

#[test]
fn autotap_does_not_count_an_already_tapped_ability() {
    let mut engine = engine(
        &["Island", "Plains", "Blue Device"],
        &["Small Artifact", "Swords to Plowshares"],
    );
    let device = named(&engine, ZoneKind::Battlefield, "Blue Device");
    let objects = engine.state.objects_mut();
    let ObjectRole::Permanent(permanent) = &mut objects.get_mut(device).unwrap().role else {
        unreachable!()
    };
    permanent.tapped = true;
    let plan = plan(&engine, cast(&engine, "Small Artifact"));
    assert_eq!(
        spent(&engine, &plan, "Island"),
        1,
        "preserve the affordable white spell"
    );
}

#[test]
fn autotap_respects_a_manually_selected_mana_source() {
    let engine = engine(
        &["Island", "Island", "Island", "Plains", "Plains", "Plains"],
        &["Dancing Scimitar", "Swords to Plowshares", "Reconstruction"],
    );
    let selected = engine
        .available_mana_abilities(PlayerId(1))
        .into_iter()
        .find(|activation| {
            engine.card_definition(activation.source) == engine.pack.id_for_name("Island")
        })
        .unwrap();
    let subject = cast(&engine, "Dancing Scimitar");
    let requirements = engine
        .requirements_for_subject(subject, &StackChoices::default())
        .unwrap();
    let plan = engine
        .auto_pay_plan_for_subject_with_selected(PlayerId(1), subject, &requirements, &[selected])
        .unwrap();
    assert!(plan.contains(&selected));
    assert_eq!(spent(&engine, &plan, "Island"), 2);
    assert_eq!(spent(&engine, &plan, "Plains"), 2);
}

#[cfg(feature = "performance-harness")]
#[test]
fn autotap_grouped_and_exhaustive_search_preserve_the_same_options() {
    let engine = engine(
        &[
            "Island", "Island", "Island", "Plains", "Plains", "Plains", "Plains", "Plains",
            "Plains", "Plains", "Plains", "Plains",
        ],
        &[
            "Dancing Scimitar",
            "Counterspell",
            "Power Sink",
            "Swords to Plowshares",
        ],
    );
    let subject = cast(&engine, "Dancing Scimitar");
    let InFlightSubject::Cast(object) = subject else {
        unreachable!()
    };
    let requirements = engine
        .requirements_for_subject(subject, &StackChoices::default())
        .unwrap();
    let fast = plan(&engine, subject);
    let exhaustive = engine
        .profiling_exhaustive_auto_pay_plan(PlayerId(1), object, &requirements, &[])
        .expect("reference payment");
    // The two searches list the same sources in different orders.
    let by_source = |mut plan: Vec<ManaAbilityActivation>| {
        plan.sort_unstable_by_key(|used| used.source);
        plan
    };
    assert_eq!(
        by_source(fast.clone()),
        by_source(exhaustive),
        "equivalent subsets share the same opportunity budget"
    );
    assert!(
        spent(&engine, &fast, "Island") <= 1,
        "double blue remains available"
    );
}

#[test]
fn autotap_keeps_manual_fallback_when_opportunity_limit_is_exceeded() {
    let mut hand = vec!["Swords to Plowshares"; 65];
    hand.push("Small Artifact");
    let engine = engine(&["Island", "Plains"], &hand);
    let selected = plan(&engine, cast(&engine, "Small Artifact"));
    // Equal sources tie by their place in the zone, which a recipient sees
    // too. Object identities are no such order.
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    let first = engine
        .available_mana_abilities(PlayerId(1))
        .into_iter()
        .min_by_key(|activation| {
            battlefield
                .iter()
                .position(|object| *object == activation.source)
        })
        .unwrap();
    assert_eq!(
        selected,
        vec![first],
        "fall back for the whole ranking, never a partial hand"
    );
}

#[test]
fn autotap_distinguishes_identical_sources_with_different_ability_costs() {
    let mut engine = engine(
        &["Mana Archive", "Mana Archive", "Plains"],
        &["Small Artifact", "Power Artifact"],
    );
    let definition = engine.pack.id_for_name("Mana Archive").unwrap();
    let mut archives = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|source| engine.card_definition(*source) == Some(definition))
        .collect::<Vec<_>>();
    archives.sort_unstable();
    let discounted = archives[0];
    let game = engine.state.active_game_id();
    engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .unlimited_mana = true;
    let aura = named(&engine, ZoneKind::Hand, "Power Artifact");
    let MagicOutcome::Suspended(targets) = engine.submit(
        meta(&engine, PlayerId(1), 100),
        MagicCommand::CastSpell { object: aura },
    ) else {
        panic!("aura target")
    };
    committed(&engine.submit(
        meta(&engine, PlayerId(1), 100),
        targets.choose_single(Target::Object(discounted)).unwrap(),
    ));
    committed(&engine.submit(meta(&engine, PlayerId(1), 101), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, PlayerId(2), 102), MagicCommand::PassPriority));
    engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .unlimited_mana = false;
    let selected = plan(&engine, cast(&engine, "Small Artifact"));
    assert_eq!(selected.len(), 1);
    assert_eq!(
        selected[0].source, archives[1],
        "keep the discounted draw ability and a separate source to pay for it"
    );
}
