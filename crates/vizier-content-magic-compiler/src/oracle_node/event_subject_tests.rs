use super::CompilePath;
use crate::gather::Gather as _;

fn source(id: &str, name: &str, text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id":id,"name":name,"layout":"normal",
        "mana_cost":if name == "Good-Fortune Unicorn" { "{1}{G}{W}" } else { "{2}{G}" },
        "type_line":if name == "Good-Fortune Unicorn" { "Creature — Unicorn" } else { "Creature — Elf Shaman" },
        "power":"2","toughness":"2","oracle_text":text
    })).unwrap()
}

#[test]
fn entry_event_binds_exact_subject_for_pump_counters_and_damage() {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    for card in [
        super::tests::probe_source(
            "Enchantment",
            "Whenever a creature enters, this enchantment deals 2 damage to it.",
        ),
        source(
            "0daed54c-ced9-4910-b62f-693f25190607",
            "Primal Forcemage",
            "Whenever another creature you control enters, that creature gets +3/+3 until end of turn.",
        ),
        source(
            "1e0cdff3-3ec5-41fc-8053-f072bae156b3",
            "Good-Fortune Unicorn",
            "Whenever another creature you control enters, put a +1/+1 counter on that creature.",
        ),
    ] {
        let (path, result) = grammar.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{}: {result:?}", card.name);
        let compiled = result.unwrap();
        let ability = &compiled.abilities[0];
        assert_eq!(
            ability.trigger_captures.as_deref(),
            Some([crate::TriggerCapture::ZoneChangeSuccessor].as_slice())
        );
        assert!(ability.spec.effects.is_empty());
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

/// The damage proposals of a program, as recipient and amount registers, in
/// the order of the program.
fn damage_proposals(
    operations: &[vizier_rules::Operation],
    into: &mut Vec<Vec<vizier_rules::Register>>,
) {
    use vizier_rules::Operation;
    for operation in operations {
        if let Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::Damage,
            inputs,
        } = operation
        {
            into.push(inputs.clone());
        } else if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            damage_proposals(then_operations, into);
            damage_proposals(else_operations, into);
        } else if let Operation::ForEach { operations, .. }
        | Operation::Simultaneous { operations, .. } = operation
        {
            damage_proposals(operations, into);
        }
    }
}

/// The entering creature and each opponent are two recipients of one batch of
/// damage (rule 120.4). The event gives the one object operand.
#[test]
fn an_entry_subject_and_each_opponent_take_one_batch_of_damage() {
    use vizier_rules::{Operation, ValueType};
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let card = source(
        "00000000-0000-4000-8000-00000000ca01",
        "Event Witness",
        "Whenever another creature you control enters, this creature deals 2 damage to it and 1 damage to each opponent.",
    );
    let (path, result) = grammar.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let compiled = result.unwrap();
    let ability = &compiled.abilities[0];
    assert_eq!(
        ability.trigger_captures.as_deref(),
        Some([crate::TriggerCapture::ZoneChangeSuccessor].as_slice())
    );
    let program = &ability.program;
    let entrants: Vec<_> = program
        .parameters
        .iter()
        .filter(|parameter| parameter.value_type == ValueType::Object)
        .collect();
    let [entrant] = entrants.as_slice() else {
        panic!("{program:?}")
    };
    let target = program
        .operations
        .iter()
        .find_map(|operation| {
            if let Operation::AsTarget { out, input } = operation
                && input == *entrant
            {
                Some(*out)
            } else {
                None
            }
        })
        .expect("a value of the entering creature");
    let amount = |register: &vizier_rules::Register| {
        program.operations.iter().find_map(|operation| {
            if let Operation::ConstInt { out, value } = operation
                && out == register
            {
                Some(*value)
            } else {
                None
            }
        })
    };
    let batches: Vec<_> = program
        .operations
        .iter()
        .filter(|operation| matches!(operation, Operation::Simultaneous { .. }))
        .collect();
    let [batch] = batches.as_slice() else {
        panic!("{program:?}")
    };
    let (mut all, mut together) = (Vec::new(), Vec::new());
    damage_proposals(&program.operations, &mut all);
    damage_proposals(std::slice::from_ref(*batch), &mut together);
    assert_eq!(all, together, "{program:?}");
    let [first, opponents @ ..] = together.as_slice() else {
        panic!("{program:?}")
    };
    assert_eq!(first.first(), Some(&target), "{program:?}");
    assert_eq!(first.get(1).and_then(amount), Some(2), "{program:?}");
    assert!(!opponents.is_empty(), "{program:?}");
    for part in opponents {
        assert_ne!(part.first(), Some(&target), "{program:?}");
        assert_eq!(part.get(1).and_then(amount), Some(1), "{program:?}");
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn entry_subject_refuses_a_recipient_that_one_operand_cannot_hold() {
    // An observer with a turn limit stores the creature and not "that
    // player".
    let audit = super::tests::audit(
        "Enchantment",
        "Whenever a creature an opponent controls enters, this enchantment deals 2 damage to it and 1 damage to that player. This ability triggers only once each turn.",
    );
    assert!(
        audit[0].refusals.iter().any(|refusal| refusal.capability
            == super::NodeCapability::Engine("the player of this event at its observer")),
        "{audit:?}"
    );
}

#[test]
fn an_entry_subject_and_a_token_definition_have_their_own_inputs() {
    let audit = super::tests::audit(
        "Enchantment",
        "Whenever a land enters, its controller creates a 1/1 green Snake creature token.",
    );
    assert!(audit[0].admitted(), "{:?}", audit[0].refusals);
}

#[test]
fn zone_player_query_reads_the_correct_object_reference() {
    use vizier_rules::{Operation, QueryKind, ValueType};
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    for (text, capture, query) in [
        (
            "Whenever another creature enters, its controller loses 1 life.",
            crate::TriggerCapture::ZoneChangeSuccessor,
            QueryKind::Controller,
        ),
        (
            "Whenever a land is put into a graveyard from the battlefield, this artifact deals 2 damage to that land's controller.",
            crate::TriggerCapture::ZoneChangePredecessor,
            QueryKind::Controller,
        ),
        (
            "Whenever a nontoken permanent is put into a player's graveyard from the battlefield, that player loses 1 life.",
            crate::TriggerCapture::ZoneChangePredecessor,
            QueryKind::ObjectOwner,
        ),
    ] {
        let card = super::tests::probe_source("Artifact", text);
        let (path, result) = grammar.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{text}");
        let compiled = result.unwrap();
        let ability = &compiled.abilities[0];
        assert_eq!(
            ability.trigger_captures.as_deref(),
            Some([capture].as_slice())
        );
        let program = &ability.program;
        assert_eq!(program.parameters[0].value_type, ValueType::Object);
        assert!(program.operations.iter().any(|op| matches!(
            op, Operation::Query {kind, inputs, ..}
            if *kind == query && inputs == &[program.parameters[0]]
        )));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn entry_subject_shares_one_snapshot_across_continuous_changes() {
    use vizier_rules::{ContributionKind, Operation};

    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let card = super::tests::probe_source(
        "Enchantment",
        "Whenever a creature you control enters, it gets +2/+0 and gains haste until end of turn.",
    );
    let (path, result) = grammar.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let compiled = result.unwrap();
    let ability = &compiled.abilities[0];
    assert_eq!(
        ability.trigger_captures.as_deref(),
        Some([crate::TriggerCapture::ZoneChangeSuccessor].as_slice())
    );
    let contributions = ability
        .continuous_programs
        .iter()
        .flat_map(|p| &p.operations)
        .filter_map(|op| {
            if let Operation::EmitContribution { kind, .. } = op {
                Some(*kind)
            } else {
                None
            }
        })
        .gather::<Vec<_>>();
    assert_eq!(
        contributions,
        [
            ContributionKind::ModifyPowerToughness,
            ContributionKind::GrantKeyword,
        ]
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn defending_player_belongs_to_the_attacking_source() {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    for (text, controller) in [
        (
            "Whenever this creature attacks, defending player mills ten cards.",
            false,
        ),
        (
            "Whenever this creature attacks, defending player loses 1 life and you gain 1 life.",
            true,
        ),
        (
            "Whenever this creature attacks and isn't blocked, defending player loses 2 life.",
            false,
        ),
        (
            "Whenever this creature becomes blocked, defending player loses 1 life.",
            false,
        ),
    ] {
        let card = source(
            "00000000-0000-4000-8000-00000000ca02",
            "Attack Witness",
            text,
        );
        let (path, result) = grammar.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let compiled = result.unwrap();
        let ability = &compiled.abilities[0];
        assert_eq!(
            ability.trigger_captures.as_deref(),
            Some([crate::TriggerCapture::DefendingPlayer].as_slice())
        );
        assert_eq!(
            vizier_content_magic::trigger_controller_parameter(&ability.program).is_some(),
            controller
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
    let other = source(
        "00000000-0000-4000-8000-00000000ca03",
        "Attack Witness",
        "Whenever another creature you control attacks, defending player loses 1 life.",
    );
    let (path, result) = grammar.compile_with_path(&other, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let compiled = result.unwrap();
    let ability = &compiled.abilities[0];
    // The defender is the one of the other creature, not of the source (rule
    // 508.5). The program asks for it with that creature.
    assert_ne!(
        ability.trigger_captures.as_deref(),
        Some([crate::TriggerCapture::DefendingPlayer].as_slice())
    );
    assert!(
        ability.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::Query {
                kind: vizier_rules::QueryKind::DefendingPlayer,
                ..
            }
        )),
        "{:?}",
        ability.program
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn turn_boundaries_distinguish_ordinal_phases_and_end_of_combat() {
    use super::{context::Lowering, trigger::lower_event};
    use crate::{TriggerControllerScope, TriggerEventKind, TriggerStep};
    use oracle_ir_grammar::model::ir::{EventSpec, PlayerRef, PlayerSet, TurnPoint};

    for (point, step) in [
        (TurnPoint::FirstMainPhaseBegins, TriggerStep::FirstMainPhase),
        (
            TurnPoint::SecondMainPhaseBegins,
            TriggerStep::SecondMainPhase,
        ),
        (TurnPoint::CombatEnds, TriggerStep::EndOfCombat),
        (TurnPoint::CleanupStepBegins, TriggerStep::Cleanup),
    ] {
        let event = EventSpec::Turn {
            point,
            players: PlayerSet::One(PlayerRef::AbilityController),
        };
        let trigger = lower_event(&mut Lowering::default(), &event).unwrap();
        assert_eq!(trigger.spec.event, TriggerEventKind::StepOrPhase);
        assert_eq!(trigger.spec.step, Some(step));
        assert_eq!(
            trigger.spec.controller_scope,
            TriggerControllerScope::SourceController
        );
    }
    let each_postcombat = EventSpec::Turn {
        point: TurnPoint::PostcombatMainPhaseBegins,
        players: PlayerSet::All,
    };
    let trigger = lower_event(&mut Lowering::default(), &each_postcombat).unwrap();
    assert_eq!(trigger.spec.controller_scope, TriggerControllerScope::Any);
    assert_eq!(trigger.spec.step, Some(TriggerStep::PostcombatMainPhase));
    assert_ne!(
        TriggerStep::PostcombatMainPhase.tag(),
        TriggerStep::SecondMainPhase.tag()
    );
    assert_eq!(
        TriggerStep::from_tag(TriggerStep::PostcombatMainPhase.tag()),
        trigger.spec.step
    );
    assert_eq!(TriggerStep::PostcombatMainPhase.schedule_step(), None);
}

#[test]
fn that_player_at_entry_is_the_observed_opponent() {
    use vizier_rules::{Operation, QueryKind};
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card = super::tests::probe_source(
        "Enchantment",
        "Whenever a land an opponent controls enters, that player loses 2 life and you gain 2 life.",
    );
    let (path, result) = grammar.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let compiled = result.unwrap();
    let ability = &compiled.abilities[0];
    assert_eq!(
        ability.trigger_captures.as_deref(),
        Some([crate::TriggerCapture::BattlefieldEntryController].as_slice())
    );
    assert_eq!(ability.program.parameters.len(), 2);
    assert!(vizier_content_magic::trigger_controller_parameter(&ability.program).is_some());
    assert!(!ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: QueryKind::Controller | QueryKind::TargetController,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let mut catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    catalog.abilities[0].trigger.as_mut().unwrap().to_zone = Some(crate::AbilityZone::Graveyard);
    assert!(vizier_content_magic::validate_catalog(&catalog, &linked).is_err());
}

#[test]
fn event_observers_lower_with_explicit_subjects() {
    use crate::{TriggerStep, TriggerSubject};
    use vizier_rules::ValueType;
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    for (kind, text, subject) in [
        (
            "Artifact",
            "Whenever a permanent you control enters tapped, untap it.",
            TriggerSubject::EnteredTappedPermanent,
        ),
        (
            "Enchantment — Aura",
            "Enchant land\nWhenever enchanted land becomes tapped, this Aura deals 2 damage to that land's controller.",
            TriggerSubject::AttachedObject,
        ),
        (
            "Enchantment — Aura",
            "Enchant creature\nWhen enchanted creature becomes tapped or is dealt damage, destroy it.",
            TriggerSubject::DamageRecipientAttachedObject,
        ),
        (
            "Enchantment — Aura",
            "Enchant land\nWhen enchanted land becomes tapped, destroy it. That land's controller may attach this Aura to a land of their choice.",
            TriggerSubject::AttachedObject,
        ),
        (
            "Enchantment — Aura",
            "Enchant land\nWhen enchanted land becomes tapped, destroy it and this Aura deals 1 damage to that land's controller. That player attaches this Aura to a land of their choice.",
            TriggerSubject::AttachedObject,
        ),
        (
            "Creature",
            "Whenever a creature dealt damage by this creature this turn dies, put a +1/+1 counter on this creature.",
            TriggerSubject::DamagedBySourceThisTurn,
        ),
        (
            "Creature",
            "Whenever this creature blocks or becomes blocked by a non-Wall creature, destroy that creature at end of combat.",
            TriggerSubject::Any,
        ),
        (
            "Creature",
            "Whenever this creature becomes blocked by a Wall, destroy that Wall at end of combat.",
            TriggerSubject::CombatAttacker,
        ),
        (
            "Creature",
            "Whenever this creature blocks a creature, destroy that creature at end of combat.",
            TriggerSubject::CombatBlocker,
        ),
        (
            "Enchantment — Aura",
            "Enchant creature\nWhenever enchanted creature blocks or becomes blocked by a non-Wall creature, destroy the other creature at end of combat.",
            TriggerSubject::AttachedObject,
        ),
    ] {
        let mut source = super::tests::probe_source(kind, text);
        if kind == "Creature" {
            source.power = Some("2".to_owned());
            source.toughness = Some("3".to_owned());
        }
        let (path, result) = grammar.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{text} {:?}",
            grammar.audit_nodes(&source)
        );
        let card = result.unwrap();
        let i = usize::from(kind == "Enchantment — Aura");
        let ability = &card.abilities[i];
        let trigger = ability.spec.trigger.as_ref().unwrap();
        assert_eq!(trigger.subject, subject, "{text}");
        assert!(ability.spec.effects.is_empty());
        if trigger.event == crate::TriggerEventKind::CombatBlock {
            let linked = &card.abilities[i + 1];
            assert_eq!(
                linked.spec.trigger.as_ref().unwrap().step,
                Some(TriggerStep::EndOfCombat)
            );
        }
        if text.contains("deals 2 damage") {
            assert!(
                matches!(ability.program.parameters.as_slice(), [object] if object.value_type == ValueType::Object)
            );
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn a_selected_host_requires_its_own_result_after_the_choice() {
    use oracle_ir_grammar::model::ir::{ObjectPhase, ObjectRef, ResultId};
    let host = |id, index, phase| ObjectRef::Result {
        result: ResultId(id),
        index,
        phase,
    };
    assert!(super::objects::after_singleton(
        &host(7, 0, ObjectPhase::After),
        7
    ));
    for invalid in [
        host(8, 0, ObjectPhase::After),
        host(7, 1, ObjectPhase::After),
        host(7, 0, ObjectPhase::Before),
        ObjectRef::EventSubject,
    ] {
        assert!(!super::objects::after_singleton(&invalid, 7));
    }
}

#[test]
fn a_block_pair_cannot_schedule_the_wrong_role_or_unify_distinct_filters() {
    use super::event_pair::{observation, opposite};
    use crate::TriggerSubject::{CombatAttacker, CombatBlocker};
    use oracle_ir_grammar::model::{
        ir,
        mtg_types::{CardType, SubType},
    };
    assert!(!opposite(CombatAttacker, &ir::BlockRole::Attacker));
    assert!(!opposite(CombatBlocker, &ir::BlockRole::Blocker));
    let pair = |event, others| ir::EventSpec::Pair {
        event,
        objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
        others,
    };
    let creature = ir::ObjectFilter::CardType(CardType::Creature);
    let wall = ir::ObjectFilter::Subtype(SubType::Wall);
    let blocks = pair(ir::PairEvent::Blocks, creature.clone());
    for other in [
        pair(ir::PairEvent::Blocks, creature),
        pair(ir::PairEvent::BecomesBlockedBy, wall),
    ] {
        let mut fixed = super::event_pair::counterpart;
        let pair = ir::EventSpec::AnyOf(vec![blocks.clone(), other]);
        assert!(observation(&pair, false, &mut fixed).is_none());
    }
}

/// Rule 509.3a: the block of the host triggers once, however many creatures
/// it blocks. Rule 509.3d needs one trigger for each pair instead.
#[test]
fn a_lone_block_by_the_host_observes_the_attached_creature() {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    for text in [
        "Enchant creature\nWhenever enchanted creature blocks, you gain 3 life.",
        "Enchant creature\nWhen enchanted creature blocks, destroy it.",
    ] {
        let source = super::tests::probe_source("Enchantment — Aura", text);
        let card = grammar.compile_with_path(&source, &rules).1.unwrap();
        let trigger = card.abilities.last().unwrap();
        let trigger = trigger.spec.trigger.as_ref().unwrap();
        assert_eq!(trigger.event, crate::TriggerEventKind::BecomesBlocking);
        assert_eq!(trigger.subject, crate::TriggerSubject::AttachedObject);
    }
    let source = super::tests::probe_source(
        "Enchantment — Aura",
        "Enchant creature\nWhenever enchanted creature blocks a creature, you gain 3 life.",
    );
    let card = grammar.compile_with_path(&source, &rules).1.unwrap();
    let trigger = card.abilities.last().unwrap();
    let trigger = trigger.spec.trigger.as_ref().unwrap();
    assert_ne!(trigger.event, crate::TriggerEventKind::BecomesBlocking);
    assert_eq!(trigger.subject, crate::TriggerSubject::AttachedObject);
}

#[test]
fn mana_tap_programs_use_the_activator_and_the_selected_mana_kind() {
    use vizier_rules::{ActionKind, Operation, QueryKind, ValueType};
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    for (set, id, parameters) in [
        (
            include_str!("../../../../fixtures/cards/sets/4ED/candidates.jsonl"),
            "97159138-c34b-416e-b079-5c952383a243",
            vec![ValueType::Player, ValueType::Int],
        ),
        (
            include_str!("../../../../fixtures/cards/sets/MKC/candidates.jsonl"),
            "706ae742-1807-44b7-a4fa-f2e26f61519a",
            vec![ValueType::Player],
        ),
        (
            include_str!("../../../../fixtures/cards/sets/DIS/candidates.jsonl"),
            "00d8efa6-a2d9-4249-8da7-b45173675329",
            vec![ValueType::Object, ValueType::Player],
        ),
    ] {
        let card = serde_json::from_str(set.lines().find(|row| row.contains(id)).unwrap()).unwrap();
        let (path, result) = grammar.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{id}");
        let node = result.unwrap();
        let ability = node
            .abilities
            .iter()
            .find(|ability| ability.spec.trigger.is_some())
            .unwrap();
        let trigger = ability.spec.trigger.as_ref().unwrap();
        assert_eq!(
            trigger.activation_cost_filter,
            crate::TriggerActivationCostFilter::TapsSource
        );
        assert_eq!(
            trigger.activation_kind_filter,
            crate::TriggerActivationKindFilter::Mana
        );
        let program = &ability.program;
        assert_eq!(
            program
                .parameters
                .iter()
                .map(|p| p.value_type)
                .collect::<Vec<_>>(),
            parameters
        );
        assert!(
            program
                .operations
                .iter()
                .any(|op| matches!(op, Operation::ApplyAction {
            kind: ActionKind::AddResource,inputs,..} if inputs[0].value_type == ValueType::Player))
        );
        assert_eq!(
            program
                .operations
                .iter()
                .any(|op| matches!(op, Operation::Query {
            kind: QueryKind::ObjectChosenColor,inputs,..} if inputs == &program.parameters[..1])),
            parameters[0] == ValueType::Object
        );
    }
}

#[test]
fn entry_actor_defender_and_second_main_keep_distinct_choice_bindings() {
    use crate::TriggerCapture::{BattlefieldEntryActor, DefendingPlayer};
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    for (set, id, capture) in [
        (
            include_str!("../../../../fixtures/cards/sets/PCY/candidates.jsonl"),
            "8104e454-77f5-4d38-894e-41ed0d74c17c",
            Some(BattlefieldEntryActor),
        ),
        (
            include_str!("../../../../fixtures/cards/sets/AFR/candidates.jsonl"),
            "058062c7-071b-4b14-903d-ae8d2876b37f",
            Some(DefendingPlayer),
        ),
        (
            include_str!("../../../../fixtures/cards/sets/DSK/candidates.jsonl"),
            "76372327-41ec-4516-abff-3b612e073629",
            None,
        ),
    ] {
        let card = serde_json::from_str(set.lines().find(|row| row.contains(id)).unwrap()).unwrap();
        let (path, result) = grammar.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{id}");
        let node = result.unwrap();
        let ability = node
            .abilities
            .iter()
            .find(|ability| ability.spec.trigger.is_some())
            .unwrap();
        assert_eq!(
            ability.trigger_captures,
            capture.map(|player| vec![player]),
            "{id}"
        );
        if capture.is_none() {
            use vizier_rules::{ActionKind, Operation, RegionKind};
            let program = &ability.program;
            let [
                Operation::ResolveRegion {
                    out: hand,
                    kind: RegionKind::Hand,
                    owner: Some(player),
                },
                Operation::ResolveRegion {
                    out: battlefield,
                    kind: RegionKind::Battlefield,
                    owner: None,
                },
                Operation::ConstInt {
                    out: mask,
                    value: 31,
                },
                Operation::ApplyAction {
                    kind: ActionKind::RegionCardSelection,
                    inputs,
                    continuation_slot: Some(0),
                    item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::Return,
            ] = program.operations.as_slice()
            else {
                panic!("unexpected hand selection")
            };
            assert_eq!(program.parameters, [*player]);
            assert_eq!(inputs, &[*player, *hand, *battlefield, *mask]);
        }
    }
}

#[test]
fn valiant_trigger_validates_the_live_source() {
    use vizier_rules::{Operation, ValueType};
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let set = include_str!("../../../../fixtures/cards/sets/BLB/candidates.jsonl");
    let id = "9ac2dcb6-dacc-4fcb-b820-9fc6744ec503";
    let card = serde_json::from_str(set.lines().find(|row| row.contains(id)).unwrap()).unwrap();
    let (path, result) = grammar.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{id}");
    let node = result.unwrap();
    let ability = node
        .abilities
        .iter()
        .find(|ability| {
            ability
                .spec
                .trigger
                .as_ref()
                .is_some_and(|trigger| trigger.event == crate::TriggerEventKind::BecomesTarget)
        })
        .unwrap();
    assert!(ability.spec.targets.is_empty());
    let program = &ability.program;
    assert!(matches!(program.parameters.as_slice(), [source, ability]
        if source.value_type == ValueType::Target && ability.value_type == ValueType::Ability));
    assert!(matches!(program.operations.as_slice(), [
        Operation::ValidateTarget { target, target_spec: 0 },
        Operation::ConstInt { value: 0, .. }, Operation::ConstInt { value: 2, .. },
        Operation::Capture { capture_tag: 0, value }, ..
    ] if *target == program.parameters[0] && target == value));
}

#[test]
fn targeted_sacrifice_requires_control_of_the_same_source() {
    use vizier_rules::{ActionKind, CONTROLLED_SOURCE_OBJECT_TARGET_SPEC, Operation};
    let card = serde_json::from_str(
        include_str!("../../../../fixtures/cards/sets/VIS/candidates.jsonl")
            .lines()
            .find(|row| row.contains(r#""name":"Tar Pit Warrior""#))
            .unwrap(),
    )
    .unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = grammar.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node);
    let card = card.unwrap();
    let ability = &card.abilities[0];
    assert!(ability.spec.targets.is_empty());
    assert!(matches!(ability.program.operations.as_slice(), [
        Operation::ValidateTarget {target, target_spec: CONTROLLED_SOURCE_OBJECT_TARGET_SPEC},
        Operation::ApplyAction {kind: ActionKind::SacrificeObject, inputs, ..},
        Operation::Return
    ] if inputs.as_slice()==[*target]));
    let scope = super::bindings::Scope {
        subject_role: super::event_subject::Role::Attacker,
        ..Default::default()
    };
    assert!(!super::objects::is_source(
        &scope,
        &oracle_ir_grammar::model::ir::ObjectRef::EventSubject
    ));
}
