//! Accepted readings and near misses of static, replacement and entry
//! abilities.
use super::{CompilePath, tests::probe_source};

fn compiles(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let mut source = probe_source(type_line, text);
    source.loyalty = type_line.contains("Planeswalker").then(|| "5".into());
    let (path, result) = grammar.compile_with_path(&source, &rules);
    if path == CompilePath::Node {
        result.map_err(|refusal| format!("{refusal:?}"))
    } else {
        Err(format!("{path:?}: {result:?}"))
    }
}

#[test]
fn an_emblem_grants_an_ability_to_described_permanents() {
    let text = "−5: You get an emblem with \"Mountains you control have \
                '{T}: This land deals 1 damage to any target.'\"";
    let card = compiles("Legendary Planeswalker — Koth", text).unwrap();
    let template = &card.emblems[&(0, 0)];
    assert_eq!(template.len(), 2);
    assert!(template[0].intrinsic);
    assert!(!template[1].intrinsic);

    let rules = crate::default_ruleset().unwrap();
    let bytes = crate::artifact::encode_structured_fixture_artifact(vec![card], &rules).unwrap();
    crate::load_cardpack(&bytes).unwrap();

    // A second change beside the granted ability has no command-zone reader.
    let mixed = "−6: You get an emblem with \"Creatures you control have haste \
                 and '{T}: Draw a card.'\"";
    assert!(compiles("Legendary Planeswalker — Koth", mixed).is_err());
}

#[test]
fn a_plural_possessive_hides_no_end_of_an_inner_quotation() {
    let display = |text: &str| crate::SourceDisplay {
        tokens: vec![crate::SourceToken::Fixed(
            vizier_content_magic::RulesTextToken::Text(text.to_owned()),
        )],
    };
    let quoted = super::emblem::inner_quotation(&display("Lands have '{T}: Draw a card.'"));
    assert_eq!(quoted, Some(display("{T}: Draw a card.")));
    let possessive = display("Lands have '{T}: Destroy your opponents' lands.'");
    assert_eq!(super::emblem::inner_quotation(&possessive), None);
}

#[test]
fn a_class_level_gates_its_grant_and_not_the_granted_ability() {
    let text = "{1}{R}: Level 2\nTreasures you control have \"{T}, Sacrifice this artifact: \
                Add two mana of any one color.\"\n{4}{R}: Level 3\nYou have no maximum \
                hand size.";
    let card = compiles("Enchantment — Class", text).unwrap();
    let granted: Vec<_> = card
        .abilities
        .iter()
        .filter(|ability| !ability.intrinsic)
        .collect();
    assert_eq!(granted.len(), 1);
    assert_eq!(granted[0].class_level, None);
    // The grant itself is a printed ability of the second level.
    assert!(
        card.abilities
            .iter()
            .any(|ability| ability.intrinsic && ability.class_level == Some(2))
    );
}

#[test]
fn a_created_redirection_protects_the_object_of_its_trigger() {
    let entered = "When this creature enters, all damage that would be dealt to it \
                   this turn is dealt to target creature instead.";
    compiles("Creature — Cleric", entered).unwrap();
    let destroyed = "When this creature enters, the next time damage would be dealt \
                     to target creature this turn, destroy that creature instead.";
    compiles("Creature — Cleric", destroyed).unwrap();
}

#[test]
fn a_prevention_body_names_an_announced_target() {
    let dealt = "{X}: Prevent the next X damage that would be dealt to you this turn. \
                 If damage is prevented this way, this creature deals that much damage \
                 to target player or planeswalker.";
    let card = compiles("Creature — Archon", dealt).unwrap();
    assert!(
        card.abilities
            .iter()
            .any(|ability| ability.event_body.is_some() && ability.spec.targets.len() == 1)
    );
    // A shared amount over described recipients has no stored effect.
    let shared = "Prevent the next X damage that would be dealt to you and/or \
                  permanents you control this turn. If damage is prevented this way, \
                  Node Probe deals that much damage to any target.";
    assert!(compiles("Instant", shared).is_err());
}

#[test]
fn a_returned_creature_can_enter_attacking_with_a_counter() {
    let entry = "Whenever this creature attacks, return target creature card from \
                 your graveyard to the battlefield tapped and attacking with a \
                 finality counter on it.";
    let card = compiles("Creature", entry).unwrap();
    assert!(card.abilities.iter().any(|ability| {
        ability.program.operations.iter().any(|operation| {
            matches!(operation, vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::PutAttackingWithChoice,
                inputs,
                ..
            } if inputs.len() == 5)
        })
    }));
}

#[test]
fn a_resolving_effect_puts_cards_onto_the_battlefield_face_down() {
    let text = "Whenever this creature deals combat damage to a player, put the top two \
                cards of that player's library onto the battlefield face down under \
                your control. They're 2/2 Cyberman artifact creatures.";
    let card = compiles("Creature", text).unwrap();
    assert!(card.abilities.iter().any(|ability| {
        ability.program.operations.iter().any(|operation| {
            matches!(operation, vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::ManifestCards,
                inputs,
                ..
            } if inputs.len() == 4)
        })
    }));
}

#[test]
fn a_kicked_entry_gives_a_quoted_ability_beside_counters() {
    let entry = |rest: &str| {
        compiles(
            "Creature",
            &format!("Kicker {{2}}\nIf this creature was kicked, it enters with {rest}"),
        )
    };
    let card = entry("a +1/+1 counter on it and with \"{T}: Draw a card.\"").unwrap();
    assert!(card.abilities.iter().any(|ability| !ability.intrinsic));

    // The grant goes beside a counter that gives no keyword of its own.
    assert!(entry("a trample counter on it and with haste.").is_err());
}

#[test]
fn a_kicked_entry_renders_the_ability_that_it_quotes() {
    let text = "Kicker {2}\nIf this creature was kicked, it enters with a +1/+1 counter on it \
                and with \"Pay 3 life: Regenerate this creature.\"";
    let mut card = compiles("Creature", text).unwrap();
    let entry = card
        .abilities
        .iter_mut()
        .find(|ability| {
            matches!(
                vizier_content_magic::decode_static_operation(&ability.program),
                Ok(
                    vizier_content_magic::StaticOperation::EntersWithCountersIfKicked {
                        ability: Some(_),
                        ..
                    }
                )
            )
        })
        .unwrap();
    // Without its printed line the sentence comes from the typed program.
    entry.display = None;
    "replacement.kicked_entry".clone_into(&mut entry.mechanic_id);
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    let rendered = report.plain_text(&catalog).unwrap();
    assert!(
        rendered.ends_with("and with \"Pay 3 life: Regenerate this creature.\""),
        "{rendered}"
    );
}

#[test]
fn a_source_shuffle_follows_instructions_that_cannot_move_the_source() {
    let shuffle = "Node Probe's owner shuffles Node Probe into their library.";
    compiles("Creature", &format!("{{1}}: Draw a card. {shuffle}")).unwrap();

    // The source could be the sacrificed or destroyed creature, which this
    // instruction would then have to find again.
    for first in ["Sacrifice a creature.", "Destroy all creatures."] {
        assert!(compiles("Creature", &format!("{{1}}: {first} {shuffle}")).is_err());
    }
}

#[test]
fn a_permanent_that_a_payment_put_in_can_be_given_an_ability() {
    compiles(
        "Sorcery",
        "You may put an artifact or creature card from your hand onto the battlefield. \
         That permanent gains haste, \"When this permanent leaves the battlefield, it deals \
         damage equal to its mana value to each creature,\" and \"At the beginning of your \
         end step, sacrifice this permanent.\"",
    )
    .unwrap();
}

#[test]
fn an_uncast_creature_that_would_enter_is_exiled_instead() {
    let rule = "If a nontoken creature would enter and it wasn't cast, exile it instead.";
    compiles("Creature", rule).unwrap();
    let timed = "Until end of turn, if a nontoken creature would enter and it wasn't cast, \
                 exile it instead.";
    compiles("Instant", timed).unwrap();

    // A token that would be created is not a move, which nothing replaces.
    let tokens = "If a creature would enter and it wasn't cast, exile it instead.";
    assert!(compiles("Creature", tokens).is_err());
}

#[test]
fn a_count_rule_can_be_created_for_this_turn() {
    for text in [
        "Until end of turn, if one or more tokens would be created under your control, twice \
         that many of those tokens are created instead.",
        "Until end of turn, if you would put one or more +1/+1 counters on a creature you \
         control, put that many plus one +1/+1 counters on it instead.",
    ] {
        compiles("Sorcery", text).unwrap();
    }

    // A rule that names tokens reads them from a permanent.
    let named = "Until end of turn, if one or more tokens would be created under your control, \
                 those tokens plus a Food token are created instead.";
    assert!(compiles("Sorcery", named).is_err());
}

#[test]
fn an_emblem_holds_a_rule_about_its_player() {
    let text = "−10: You get an emblem with \"You may activate loyalty abilities of \
                planeswalkers you control on any player's turn any time you could cast an \
                instant.\"";
    let card = compiles("Legendary Planeswalker — Teferi", text).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let bytes = crate::artifact::encode_structured_fixture_artifact(vec![card], &rules).unwrap();
    crate::load_cardpack(&bytes).unwrap();
}

/// The ability that a permanent grants is the creator of its emblem.
#[test]
fn a_granted_ability_creates_its_emblem() {
    let text = "Enchant planeswalker\nEnchanted planeswalker has \"[−12]: You get an emblem \
                with 'You may activate loyalty abilities of planeswalkers you control on any \
                player's turn any time you could cast an instant.'\"";
    let card = compiles("Enchantment — Aura", text).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let bytes = crate::artifact::encode_structured_fixture_artifact(vec![card], &rules).unwrap();
    crate::load_cardpack(&bytes).unwrap();
}

#[test]
fn protection_reads_a_quality_that_only_permanents_have() {
    for text in [
        "Protection from permanents with corruption counters on them",
        "Wraiths you control have protection from Ring-bearers.",
    ] {
        compiles("Creature", text).unwrap();
    }
    // Only the permanents of one player are not a quality that is held by
    // permanents alone.
    let opposed = "Protection from creatures your opponents control";
    assert!(compiles("Creature", opposed).is_err());
}

#[test]
fn an_attack_ban_names_the_players_of_the_creature_itself() {
    for text in [
        "This creature can't attack its owner.",
        "This creature can't attack a player it has already attacked this turn.",
    ] {
        compiles("Creature", text).unwrap();
    }
    // The players that another creature attacked have no reading here.
    let others = "Creatures you control can't attack a player it has already attacked this turn.";
    assert!(compiles("Creature", others).is_err());
}

#[test]
fn a_duplicate_follows_the_card_that_an_instruction_sacrificed_or_hid() {
    let kicked = "Kicker {1}{B}\nReturn target nontoken, nonland permanent to its owner's \
                  hand. If this spell was kicked, conjure a duplicate of that card into your \
                  hand. It perpetually gains prismatic.";
    compiles("Instant", kicked).unwrap();
    let sacrificed = "Target opponent sacrifices a nontoken creature of their choice. If that \
                      creature had mana value 2 or less, conjure a duplicate of it into your \
                      hand. That duplicate perpetually gains prismatic.";
    compiles("Instant", sacrificed).unwrap();
    // A token can be sacrificed, and a token is no card.
    let any = sacrificed.replace("nontoken creature", "creature");
    assert!(compiles("Instant", &any).is_err());
    let token = kicked.replace("nontoken, nonland", "nonland");
    assert!(compiles("Instant", &token).is_err());
}

#[test]
fn counter_words_take_a_permanent_or_a_player_as_one_target() {
    for text in [
        "Remove up to five counters from target artifact, creature, planeswalker, or \
         opponent.",
        "Choose a counter on target permanent or player. Give that permanent or player \
         another counter of that kind.",
    ] {
        compiles("Sorcery", text).unwrap();
    }
    // Every counter from a permanent or a player is another removal.
    let every = "Remove all counters from target creature or opponent.";
    assert!(compiles("Sorcery", every).is_err());
}

#[test]
fn one_ability_conjures_cards_of_several_names() {
    let modes = "Choose one —\n• Conjure a card named Plummet into your hand.\n• Conjure a card \
                 named Naturalize into your hand.";
    compiles("Instant", modes).unwrap();
    let each = "When this creature enters, conjure a card named Darksteel Ingot and a card \
                named Darksteel Plate into your hand.";
    compiles("Creature", each).unwrap();
    // Permanents of two names would enter in two events.
    let enter = "Conjure a card named Darksteel Ingot and a card named Darksteel Plate onto \
                 the battlefield.";
    assert!(compiles("Sorcery", enter).is_err());
}

#[test]
fn tokens_enter_with_counters_of_the_instruction() {
    let copy = "When this creature enters, create a token that's a copy of target creature you \
                control, except it enters with an additional +1/+1 counter on it.";
    compiles("Creature", copy).unwrap();
    let counted = "Whenever this creature attacks, create a 0/0 green Ooze creature token. The \
                   token enters with X +1/+1 counters on it, where X is the number of other \
                   creatures you control.";
    compiles("Creature", counted).unwrap();
}

#[test]
fn an_artifact_change_replaces_every_artifact_subtype() {
    let treasure = "When this creature enters, target creature becomes a Treasure artifact with \
                    \"{T}, Sacrifice this artifact: Add one mana of any color\" and loses all \
                    other card types and abilities.";
    compiles("Creature", treasure).unwrap();
}

#[test]
fn lands_that_lose_their_types_and_abilities_gain_others() {
    let attached = "Enchant land\nEnchanted land loses all land types and abilities and has \
                    \"{T}: Add {C}\" and \"{T}, Pay 1 life: Add one mana of any color.\"";
    compiles("Enchantment — Aura", attached).unwrap();
    let group = "Lands your opponents control lose all land types and abilities, and they gain \
                 \"{T}: Add one mana of any color.\"";
    compiles("Enchantment", group).unwrap();
}

#[test]
fn protection_from_each_opponent_reads_the_controller() {
    let grant = "{T}, Sacrifice this creature: Target permanent you control gains protection \
                 from each of your opponents until end of turn.";
    compiles("Creature", grant).unwrap();
}

#[test]
fn protection_from_the_chosen_player_reads_the_entry_choice() {
    let chosen = "As this creature enters, choose a player.\nThis creature has protection from \
                  the chosen player.";
    compiles("Creature", chosen).unwrap();
    // A permanent that gains the protection made no choice of its own.
    let grant = "As this creature enters, choose a player.\n{T}: Target creature gains \
                 protection from the chosen player until end of turn.";
    assert!(compiles("Creature", grant).is_err());
}

#[test]
fn a_timed_rule_forbids_life_loss() {
    compiles("Instant", "You can't lose life this turn.").unwrap();
    compiles("Instant", "Players can't lose life this turn.").unwrap();
    // No single reader knows the objects that cause a loss.
    assert!(compiles("Instant", "You can't search libraries this turn.").is_err());
}

#[test]
fn a_permanent_locks_a_life_total() {
    compiles("Artifact Creature — Golem", "Your life total can't change.").unwrap();
    // A player whom the card does not name has no rule of this kind.
    assert!(compiles("Sorcery", "Target player's life total can't change.").is_err());
}

#[test]
fn a_resolution_chooses_a_fixed_quality_or_a_color() {
    for fixed in ["artifacts", "colorless"] {
        let grant = format!(
            "Target creature you control gains protection from {fixed} or from the color \
             of your choice until end of turn."
        );
        compiles("Instant", &grant).unwrap();
    }
    // No rule names another first quality.
    let creatures = "Target creature you control gains protection from creatures or from \
                     the color of your choice until end of turn.";
    assert!(compiles("Instant", creatures).is_err());
}

#[test]
fn moved_cards_on_the_battlefield_take_a_granted_ability() {
    let food = "Put onto the battlefield under your control all creature cards in your \
                opponents' graveyards that were put there from the battlefield this turn. \
                They are Food artifacts with \"{2}, {T}, Sacrifice this artifact: You gain \
                3 life.\" (They lose all other types and subtypes.)";
    compiles("Sorcery", food).unwrap();
    // A card that stays in a graveyard is not a permanent.
    let cards = "Target creature card in your graveyard gains flying until end of turn.";
    assert!(compiles("Instant", cards).is_err());
}

#[test]
fn an_emblem_takes_an_activated_ability_that_pays_with_other_objects() {
    let tap = "You get an emblem with \"Tap an untapped artifact you control: This emblem \
               deals 1 damage to any target.\"";
    compiles("Sorcery", tap).unwrap();
    // An emblem cannot pay a cost that taps itself.
    let own = "You get an emblem with \"{T}: Draw a card.\"";
    assert!(compiles("Sorcery", own).is_err());
}

#[test]
fn the_controller_of_a_taken_permanent_is_the_one_before_the_change() {
    let text = "Gain control of target nonland permanent an opponent controls. That \
                opponent draws three cards.";
    compiles("Sorcery", text).unwrap();
}

#[test]
fn a_test_and_a_target_read_the_two_sides_of_a_block() {
    let text = "When this creature dies, if it was blocked this turn, you gain 4 life.";
    compiles("Creature — Elf Druid", text).unwrap();
    // The record tells the creature that blocked from the one it blocked.
    let blocker = "Node Probe deals 4 damage to target creature that blocked this turn.";
    compiles("Instant", blocker).unwrap();
}

#[test]
fn a_permission_takes_the_cards_of_two_exiles() {
    let text = "When Node Probe enters, exile target card other than a basic land card \
                from an opponent's graveyard. Search that player's graveyard, hand, and \
                library for any number of cards with the same name as that card and exile \
                them. Then that player shuffles. For as long as you control Node Probe, \
                you may play one of the exiled cards, and you may spend mana as though \
                it were mana of any color to cast it.";
    compiles("Legendary Creature — Human Ninja", text).unwrap();
}

#[test]
fn a_permission_names_the_event_of_its_use() {
    let text = "{2}{R}: Exile the top card of your library. You may play that card this \
                turn. When you play a card this way, Node Probe deals 2 damage to each \
                player.";
    compiles("Enchantment", text).unwrap();
}

#[test]
fn a_permanent_that_becomes_an_aura_states_the_host_of_its_other_abilities() {
    let form = "When this enchantment enters, it becomes an Aura with enchant creature. \
                Manifest the top card of your library and attach this enchantment to it.\
                \nEnchanted creature has flying.";
    compiles("Enchantment", form).unwrap();
    // Without the change no ability says what the enchantment enchants.
    let bare = "When this enchantment enters, manifest the top card of your library.\
                \nEnchanted creature has flying.";
    assert!(compiles("Enchantment", bare).is_err());
}

#[test]
fn a_card_in_a_graveyard_gains_embalm_for_a_turn() {
    let embalm = "Target creature card in your graveyard gains embalm until end of \
                  turn. The embalm cost is equal to its mana cost.";
    compiles("Instant", embalm).unwrap();
    // A card there has no use for a keyword of the battlefield.
    let flying = "Target creature card in your graveyard gains flying until end of turn.";
    assert!(compiles("Instant", flying).is_err());
}

#[test]
fn a_rule_and_a_counted_change_of_a_group_are_two_contributions() {
    let swarming = "Each Skeleton you control has trample, attacks each combat if able, \
                    and gets +X/+0, where X is the number of other Skeletons you control.";
    compiles("Enchantment", swarming).unwrap();
}

#[test]
fn an_entry_offer_takes_a_payment_with_objects() {
    use vizier_content_magic::{EntryAct, EntryCost, EntryQuestion, decode_entry_program};

    let acts = |type_line: &str, text: &str| {
        let card = compiles(type_line, text).unwrap();
        card.abilities
            .iter()
            .filter_map(|ability| decode_entry_program(&ability.program).ok().flatten())
            .flat_map(|program| program.questions)
            .map(|question| match question {
                EntryQuestion::Offer(EntryCost::Objects(objects)) => {
                    Some((objects.act, objects.count, objects.otherwise_graveyard))
                }
                EntryQuestion::Offer(
                    EntryCost::Free
                    | EntryCost::Life(_)
                    | EntryCost::Reveal(_)
                    | EntryCost::Sacrifice { .. },
                )
                | EntryQuestion::Choice(_) => None,
            })
            .collect::<Vec<_>>()
    };
    let discard = "If this artifact would enter, you may discard a land card instead. \
                   If you do, put this artifact onto the battlefield. If you don't, \
                   put it into its owner's graveyard.";
    assert_eq!(
        acts("Artifact", discard),
        [Some((EntryAct::Discard, Some(1), true))]
    );
    let behold = "({T}: Add {U}.)\nAs this land enters, you may behold a Jace. If you \
                  don't, this land enters tapped. (To behold a Jace, choose a Jace you \
                  control or reveal a Jace card from your hand.)\n{2}{U}, {T}: Empower \
                  Jace 2.";
    assert_eq!(
        acts("Land — Island", behold),
        [Some((EntryAct::Behold, Some(1), false))]
    );
    let reveal = "As this creature enters, you may reveal any number of other artifact \
                  cards from your hand. This creature enters with a +1/+1 counter on it \
                  for each card revealed this way.";
    assert_eq!(
        acts("Artifact Creature — Construct", reveal),
        [Some((EntryAct::Reveal, None, false))]
    );
    let exiled = "As this creature enters, you may put two cards your opponents own \
                  from exile into their owners' graveyards. If you do, this creature \
                  enters with four +1/+1 counters on it.";
    assert_eq!(
        acts("Creature — Eldrazi Processor", exiled),
        [Some((EntryAct::ExiledToGraveyard, Some(2), false))]
    );
    let free = "You may have this land enter tapped. If you do, you get two rad counters.";
    assert_eq!(acts("Land", free), [None]);
    // A sacrifice is not a payment that this offer can name.
    let sacrifice = "If this artifact would enter, you may sacrifice a creature \
                     instead. If you do, put this artifact onto the battlefield. \
                     If you don't, put it into its owner's graveyard.";
    assert!(compiles("Artifact", sacrifice).is_err());
}

#[test]
fn a_shuffled_face_down_pile_of_creature_cards_is_manifested() {
    let reminder = "(To manifest a card, put it onto the battlefield face down as a \
                    2/2 creature. Turn it face up any time for its mana cost if it's a \
                    creature card.)";
    let graveyard = format!(
        "Exile all creature cards from target player's graveyard in a face-down pile, \
         shuffle that pile, then manifest those cards. {reminder}"
    );
    compiles("Sorcery", &graveyard).unwrap();
    let combat = format!(
        "When this creature deals combat damage to a player, exile it and the top card \
         of your library in a face-down pile, shuffle that pile, then manifest those \
         cards. {reminder}"
    );
    compiles("Creature — Human Monk", &combat).unwrap();
}

#[test]
fn a_listed_choice_of_two_land_types_or_colors_is_stored() {
    let roots = |first: &str, second: &str| {
        compiles(
            "Enchantment",
            &format!(
                "As this enchantment enters, choose {first} or {second}.\nWhenever a \
                 land of the chosen type an opponent controls becomes tapped, you gain \
                 1 life."
            ),
        )
    };
    roots("Island", "Swamp").unwrap();
    // No list holds this pair.
    assert!(roots("Island", "Forest").is_err());
    compiles(
        "Enchantment",
        "As this enchantment enters, choose black or red.",
    )
    .unwrap();
    assert!(
        compiles(
            "Enchantment",
            "As this enchantment enters, choose black or white."
        )
        .is_err()
    );
}

#[test]
fn a_manifested_pile_after_another_action_refuses() {
    let text = "You gain 1 life.\nExile all creature cards from target player's graveyard \
                in a face-down pile, shuffle that pile, then manifest those cards.";
    let refusal = compiles("Sorcery", text).unwrap_err();
    assert!(
        refusal.contains("a manifested pile after another action"),
        "{refusal}"
    );
}

#[test]
fn damage_to_you_or_a_permanent_has_its_amount() {
    let equity = "As this enchantment enters, choose black or red.\nAt the beginning of \
                  your upkeep, sacrifice this enchantment unless you pay {1}{W}.\n\
                  Whenever a creature of the chosen color deals damage to you or a white \
                  creature you control, this enchantment deals that much damage to that \
                  creature.";
    compiles("Enchantment", equity).unwrap();
}

#[test]
fn a_card_enters_attached_to_a_described_permanent() {
    let yours = "{W}, {T}: Put target Aura card from a graveyard onto the battlefield \
                 under your control attached to a creature you control.";
    compiles("Creature — Human Nomad Cleric", yours).unwrap();
    // A reflexive ability cannot read the tokens of its first ability.
    let token = "At the beginning of your upkeep, create a 2/1 white and black Inkling \
                 creature token with flying. When you do, return up to one target Aura or \
                 Equipment card from your graveyard to the battlefield attached to that \
                 token.";
    let refusal = compiles("Enchantment", token).unwrap_err();
    assert!(
        refusal.contains("no record of the created tokens"),
        "{refusal}"
    );
}

#[test]
fn a_timed_rule_leaves_out_the_chosen_creature() {
    let cry = "Target opponent chooses a creature they control. Other creatures they \
               control can't block this turn.";
    compiles("Sorcery", cry).unwrap();
}

#[test]
fn protection_names_spells_of_one_quality() {
    let caretaker = "{W}, {T}: Target permanent you control gains protection from instant \
                     spells and from sorcery spells until end of turn.";
    compiles("Creature — Human Cleric", caretaker).unwrap();
    let colored = "Flying, protection from spells that are one or more colors";
    compiles("Creature — Eldrazi", colored).unwrap();
}

#[test]
fn a_token_enters_blocking_and_a_copy_does_not() {
    let foliage = "Cast this spell only during combat after blockers are declared.\n\
                   Create a 1/1 green Saproling creature token that's blocking target \
                   creature attacking you.\nDraw a card.";
    compiles("Instant", foliage).unwrap();
    let mirror = "Cast this spell only during the declare blockers step.\nFor each \
                  creature attacking you or a planeswalker you control, create a token \
                  that's a copy of that creature and that's blocking that creature. \
                  Exile those tokens at end of combat.";
    let refusal = compiles("Instant", mirror).unwrap_err();
    assert!(refusal.contains("token that enters blocking"), "{refusal}");
}

#[test]
fn a_returned_group_has_counters_or_other_changes_of_its_entry() {
    let revival = "Each player returns each creature card from their graveyard to the \
                   battlefield with an additional -1/-1 counter on it.";
    compiles("Sorcery", revival).unwrap();
    let ability = "{T}: Each player returns each creature card from their graveyard to \
                   the battlefield with an additional -1/-1 counter on it.";
    compiles("Artifact", ability).unwrap();
    let both = "{T}: Exile target card from a graveyard.\n{6}, {T}, Sacrifice this artifact: \
                Put each creature card exiled with this artifact onto the battlefield under \
                your control with a flying counter on it. Each of them is a 1/1 Spirit in \
                addition to its other types. Activate only as a sorcery.";
    let refusal = compiles("Artifact", both).unwrap_err();
    assert!(
        refusal.contains("a countered group with other changes"),
        "{refusal}"
    );
}

#[test]
fn hexproof_from_a_chosen_color_is_a_choice_of_five_bodies() {
    let text =
        "{1}{W}: Choose a color. This creature gains hexproof from that color until end of turn.";
    let card = compiles("Creature — Human", text).unwrap();
    let choice = card.abilities[0].spec.mode_choice.as_ref().unwrap();
    assert!(choice.extension.choose_on_resolution);
    assert_eq!(choice.modes.len(), 5);
    // Becoming that color in a branch would need the words of a modal ability.
    let becomes = "{1}, Discard a card: Until end of turn, this creature becomes the color of your choice and gains hexproof from that color.";
    assert!(compiles("Creature — Turtle", becomes).is_err());
}

#[test]
fn an_entry_choice_of_profiles_adds_the_card_types_of_the_face() {
    let plasma = "As this creature enters, it becomes your choice of a 3/3 creature, a 2/2 \
                  creature with flying, or a 1/6 creature with defender.";
    compiles("Creature — Elemental Shapeshifter", plasma).unwrap();
    let clay = "As this creature enters, it becomes your choice of a 3/3 artifact creature, \
                a 2/2 artifact creature with flying, or a 1/6 artifact creature with defender.";
    let refusal = compiles("Creature — Shapeshifter", clay).unwrap_err();
    assert!(refusal.contains("card type the face lacks"), "{refusal}");
}

#[test]
fn a_copy_replaces_the_artifact_types_of_the_copied_object() {
    let mech = "You may have this Vehicle enter as a copy of a creature an opponent \
                controls, except it's a Vehicle artifact with crew 3 and it loses all \
                other card types.\nCrew 3";
    compiles("Artifact — Vehicle", mech).unwrap();
}
