use super::*;
use crate::game::query::TargetObservation;
use crate::game::{CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::EventTransaction;
use vizier_core::{ActorId, ClientCommandId, MatchId};

#[test]
fn target_offers_borrow_staged_state_and_rollback_without_history() {
    crate::game::query::library_recruitment_tests::recruitment_requires_own_library_permanent_subtype_and_inclusive_mana_value();
    crate::game::query_transmute::tests::source_mana_value_uses_retained_information_and_exact_library_membership();
    crate::game::query::soulshift_zone_target_checks_owner_subtype_and_inclusive_mana_value();
    crate::game::query::power_numeric_target_rejects_noncreatures();
    crate::game::query::power_target_bounds_use_current_power_and_chosen_x();
    crate::game::fight::tests::fight_target_pair_accepts_disjoint_and_typeless_creatures();
    let cards = include_str!("../../../../fixtures/cards/supported-playtest.jsonl")
        .lines()
        .filter(|line| {
            line.contains("\"name\":\"Mountain\"") || line.contains("\"name\":\"Stone Rain\"")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let pack = crate::CardPack::from_json_lines(&cards).expect("target fixture");
    let mountain = pack.id_for_name("Mountain").expect("Mountain");
    let rain = pack.id_for_name("Stone Rain").expect("Stone Rain");
    let mut reference = MagicEngine::new_with_opening_hands(
        MatchId([43; 16]),
        [4; 32],
        pack,
        [
            (PlayerId(1), vec![mountain, rain]),
            (PlayerId(2), vec![mountain, mountain]),
        ],
        2,
    )
    .expect("engine");
    let mut staged = reference.clone();
    let initial = staged.state.clone();
    let history_len = staged.batches.len();
    let hand = reference.objects_in(reference.location(ZoneKind::Hand, Some(PlayerId(1))));
    let land = *hand
        .iter()
        .find(|id| reference.card_definition(**id) == Some(mountain))
        .expect("land");
    let source = *hand
        .iter()
        .find(|id| reference.card_definition(**id) == Some(rain))
        .expect("spell");
    let ability = reference.spell_ability(source).expect("ability").clone();
    let source = ObjectReference::Live(source);
    let bindings = TargetOfferBindings {
        observation: TargetObservation::default(),
        variables: None,
        modes: None,
        choices: None,
        source_colors: None,
    };
    let before =
        reference.legal_target_groups_for_ability(&ability, PlayerId(1), &source, bindings);
    assert_eq!(before.len(), 1);
    assert!(before[0].legal_targets.is_empty());
    let meta = MagicCommandMeta {
        match_id: reference.match_id(),
        command_id: ClientCommandId(1),
        actor: ActorId(101),
        player: PlayerId(1),
        base_revision: reference.state.revision,
        origin: CommandOrigin::Player,
    };
    let MagicOutcome::Committed(batch) =
        reference.submit(meta, MagicCommand::PlayLand { object: land })
    else {
        panic!("play land");
    };
    let expected =
        reference.legal_target_groups_for_ability(&ability, PlayerId(1), &source, bindings);
    assert_eq!(expected[0].legal_targets.len(), 1);
    {
        let mut transaction = EventTransaction::new(&mut staged.state, 100);
        for event in &batch.events {
            transaction.stage(event).expect("stage production event");
        }
        let query = RulesQuery::new(
            transaction.state(),
            &staged.pack,
            &staged.characteristic_rules,
        );
        assert_eq!(
            query.legal_target_groups_for_ability(&ability, PlayerId(1), &source, bindings),
            expected
        );
        assert_eq!(transaction.state().revision, initial.revision);
        assert_eq!(
            staged.batches.len(),
            history_len,
            "query does not commit a batch"
        );
    }
    assert_eq!(staged.state, initial);
    assert_eq!(
        staged.legal_target_groups_for_ability(&ability, PlayerId(1), &source, bindings),
        before
    );
}

#[test]
fn mandatory_distinct_slot_prunes_only_an_impossible_first_choice() {
    use vizier_content_magic::{TargetChooser, TargetGroupDefinition};
    use vizier_core::ObjectId;

    let first = Target::Object(ObjectId::from_parts(1, 1));
    let second = Target::Object(ObjectId::from_parts(2, 1));
    let target = |predicate, minimum| TargetGroupDefinition {
        maximum_source_counter: None,
        minimum,
        maximum: 1,
        predicate,
        distinct: false,
        chooser: TargetChooser::AbilityController,
    };
    let offer = |id, minimum, legal_targets| PendingTargetGroup {
        id,
        minimum,
        maximum: 1,
        ordered: false,
        allow_repeated: true,
        legal_targets,
        candidate_partitions: Vec::new(),
        relations: Vec::new(),
    };
    let donor = target(TargetPredicate::Permanent, 1);
    for (minimum, recipients, expected_donors) in [
        (0, vec![first], vec![first]),
        (1, vec![first], Vec::new()),
        (1, vec![first, second], vec![first]),
    ] {
        let recipient = target(
            TargetPredicate::PermanentOtherThanTarget { target_group: 1 },
            minimum,
        );
        let mut groups = [
            offer(1, 1, vec![first]),
            offer(2, u32::from(minimum), recipients),
        ];
        restrict_single_distinct_recipient(&[&donor, &recipient], &[], &mut groups);
        let completion = crate::game::actions::target_groups_have_completion(&groups);
        assert_eq!(completion, !expected_donors.is_empty());
        if completion {
            assert_eq!(groups[0].legal_targets, expected_donors);
        }
    }
}
