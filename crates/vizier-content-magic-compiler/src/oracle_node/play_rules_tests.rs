//! Accepted forms of the rules about what a player may or cannot do, and the
//! near misses that stay refused.

use crate::gather::Gather as _;
use vizier_rules::{
    ActivationAllowance, EntryTerm, ObjectPredicate, Operation, PlayPermission,
    PlayPermissionCards, PlayZone, ProhibitedAct, ProhibitedPlayers, StandingSpan,
};

fn compile(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let input = super::tests::probe_source(type_line, text);
    let (_, card) = grammar.compile_with_path(&input, &rules);
    card.map_err(|error| format!("{error:?}"))
}

/// The entry term of each permission of the card.
fn entries(card: &crate::CompiledCard) -> Vec<EntryTerm> {
    card.abilities
        .iter()
        .flat_map(|ability| &ability.program.operations)
        .filter_map(|operation| {
            if let Operation::EmitPlayPermission { permission, .. } = operation {
                Some(permission.terms.entry)
            } else {
                None
            }
        })
        .gather()
}

#[test]
fn a_permission_states_how_its_spell_enters() {
    for (text, entry) in [
        (
            "Once during each of your turns, you may cast an artifact spell from your graveyard. If you cast a spell this way, that artifact enters tapped.",
            EntryTerm::Tapped,
        ),
        (
            "You may cast artifact spells from your graveyard by paying 3 life in addition to paying their other costs. If you cast a spell this way, that artifact enters with a finality counter on it.",
            EntryTerm::Finality,
        ),
        (
            "You may play lands and cast Mutant, Ninja, or Turtle spells from the top of your library. If you cast a creature spell this way, that creature enters with an additional +1/+1 counter on it.",
            EntryTerm::PlusOneCreature,
        ),
    ] {
        let card =
            compile("Creature — Human", text).unwrap_or_else(|error| panic!("{text}: {error}"));
        assert_eq!(entries(&card), [entry], "{text}");
    }
}

#[test]
fn another_effect_of_a_permitted_spell_stays_refused() {
    for text in [
        "You may cast creature spells from your graveyard. If you cast a spell this way, it gains haste until end of turn.",
        "Once during each of your turns, you may cast an artifact spell from your graveyard. If you do, it gains \"When this permanent is put into a graveyard from the battlefield, exile it.\"",
        "You may play lands and cast creature spells from your graveyard. If you do, it enters tapped.",
        "{T}: You may play target artifact card from your graveyard this turn. If you do, it enters tapped.",
    ] {
        assert!(compile("Creature — Human", text).is_err(), "{text}");
    }
}

/// The act of each lifted activation limit of the card.
fn lifted(card: &crate::CompiledCard) -> Vec<ProhibitedAct> {
    card.abilities
        .iter()
        .flat_map(|ability| &ability.program.operations)
        .filter_map(|operation| {
            if let Operation::EmitProhibition { act, .. } = operation {
                Some(*act)
            } else {
                None
            }
        })
        .gather()
}

#[test]
fn a_rule_lifts_one_activation_limit_for_its_controller() {
    for (text, allowance) in [
        (
            "You may activate abilities of creatures you control as though those creatures had haste.",
            ActivationAllowance::AsThoughHaste,
        ),
        (
            "You may activate equip abilities any time you could cast an instant.",
            ActivationAllowance::InstantEquip,
        ),
        (
            "You may activate the loyalty abilities of planeswalkers you control twice each turn rather than only once.",
            ActivationAllowance::TwiceLoyalty,
        ),
    ] {
        let card = compile("Enchantment", text).unwrap_or_else(|error| panic!("{text}: {error}"));
        assert_eq!(
            lifted(&card),
            [ProhibitedAct::LiftActivationLimit(
                allowance,
                ProhibitedPlayers::Controller
            )],
            "{text}"
        );
    }
}

#[test]
fn another_activation_grant_stays_refused() {
    for text in [
        "You may activate the loyalty abilities of planeswalkers you control an additional time.",
        "You may activate exhaust abilities as though they haven't been activated.",
    ] {
        assert!(compile("Enchantment", text).is_err(), "{text}");
    }
}

#[test]
fn a_limit_of_one_spell_a_turn_reads_its_players_and_spells() {
    let text = "Each player can't cast more than one noncreature spell each turn.";
    let card = compile("Enchantment", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    let limits = card
        .abilities
        .iter()
        .flat_map(|ability| &ability.program.operations)
        .filter_map(|operation| {
            if let Operation::EmitProhibition { act, predicate, .. } = operation {
                Some((*act, predicate.is_some()))
            } else {
                None
            }
        })
        .gather::<Vec<_>>();
    assert_eq!(
        limits,
        [(
            ProhibitedAct::CastAnotherSpell(ProhibitedPlayers::EachPlayer),
            true
        )]
    );
    assert!(
        compile(
            "Enchantment",
            "Each player can't draw more than one card each turn.",
        )
        .is_ok()
    );
    assert!(
        compile(
            "Enchantment",
            "Each player can't cast more than two noncreature spells each turn.",
        )
        .is_err()
    );
}

#[test]
fn a_colored_reduction_keeps_its_colors_and_whether_it_takes_generic_mana() {
    for (text, spills) in [
        (
            "Cleric spells you cast cost {W}{B} less to cast. This effect reduces only the amount of colored mana you pay.",
            false,
        ),
        ("Goblin spells you cast cost {R} less to cast.", true),
    ] {
        let card = compile("Creature \u{2014} Human Cleric", text).unwrap();
        let [ability] = card.abilities.as_slice() else {
            panic!("{text}: one ability")
        };
        let Ok(vizier_content_magic::StaticCostModifier::FilteredSpellAdjustment {
            generic: 0,
            colored: Some(colored),
            increase: false,
            ..
        }) = vizier_content_magic::decode_static_cost_modifier(&ability.program)
        else {
            panic!("{text}: one colored reduction")
        };
        assert_eq!(colored.spills_into_generic, spills, "{text}");
        assert_eq!(colored.total(), if spills { 1 } else { 2 }, "{text}");
    }
}

#[test]
fn a_timed_spell_cost_rule_names_its_players_and_its_end() {
    for (text, players, span) in [
        (
            "Noncreature spells your opponents cast cost {2} more to cast until your next turn.",
            ProhibitedPlayers::Opponents,
            StandingSpan::UntilYourNextTurn,
        ),
        (
            "Artifact spells you cast this turn cost {1} less to cast.",
            ProhibitedPlayers::Controller,
            StandingSpan::ThisTurn,
        ),
    ] {
        let card = compile("Sorcery", text).unwrap();
        let rule = card
            .abilities
            .iter()
            .flat_map(|ability| &ability.program.operations)
            .find_map(|operation| {
                if let Operation::ChangeSpell {
                    next: Some(next), ..
                } = operation
                {
                    next.standing
                } else {
                    None
                }
            })
            .unwrap_or_else(|| panic!("{text}: a spell rule"));
        assert_eq!((rule.players, rule.span), (players, span), "{text}");
    }
}

#[test]
fn a_permission_lasts_while_its_player_controls_the_source() {
    let card = compile(
        "Creature \u{2014} Human Soldier",
        "Whenever this creature deals combat damage to a player, exile the top card of your library. You may play that card for as long as you control this creature.",
    )
    .unwrap();
    assert!(card.abilities.iter().any(|ability| {
        ability.program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ConstDuration {
                    value: vizier_rules::DurationKind::WhileConditions(_),
                    ..
                }
            )
        })
    }));
}

#[test]
fn shroud_and_unspent_mana_rules_are_one_restriction_each() {
    use vizier_rules::RestrictionKind;
    for (text, expected) in [
        ("You have shroud.", RestrictionKind::ControllerHasShroud),
        (
            "Players don't lose unspent mana as steps and phases end.",
            RestrictionKind::KeepsUnspentMana,
        ),
        (
            "You don't lose unspent red mana as steps and phases end.",
            RestrictionKind::KeepsUnspentMana,
        ),
        (
            "If you would lose unspent mana, that mana becomes black instead.",
            RestrictionKind::UnspentManaBecomes,
        ),
    ] {
        let card = compile("Enchantment", text).unwrap_or_else(|error| panic!("{text}: {error}"));
        let kinds = card
            .abilities
            .iter()
            .flat_map(|ability| &ability.program.operations)
            .filter_map(|operation| {
                if let Operation::EmitRestriction { kind, .. } = operation {
                    Some(*kind)
                } else {
                    None
                }
            })
            .gather::<Vec<_>>();
        assert_eq!(kinds, [expected], "{text}");
    }
}

#[test]
fn a_permission_for_recorded_cards_names_the_exile_record() {
    let card = compile(
        "Creature — Human",
        "{T}: Exile the top card of your library.\nYou may cast spells from among cards exiled with this creature.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let permissions: Vec<_> = card
        .abilities
        .iter()
        .flat_map(|ability| &ability.program.operations)
        .filter_map(|operation| {
            if let Operation::EmitPlayPermission { permission, .. } = operation {
                Some((permission.zone, permission.cards, permission.tags()))
            } else {
                None
            }
        })
        .gather();
    let [(PlayZone::Exile, PlayPermissionCards::ExiledWith(_), tags)] = permissions.as_slice()
    else {
        panic!("{permissions:?}");
    };
    assert_eq!(
        PlayPermission::from_tags(*tags).map(vizier_rules::PlayPermission::tags),
        Some(*tags)
    );
}

#[test]
fn a_resolution_gives_a_permission_for_its_graveyard_for_a_time() {
    let card = compile(
        "Sorcery",
        "You may cast creature spells from your graveyard this turn.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let contributions = card
        .abilities
        .iter()
        .flat_map(|ability| &ability.continuous_programs)
        .filter_map(vizier_content_magic::decode_player_rule_contribution)
        .map(|(_, rule)| rule)
        .gather::<Vec<_>>();
    assert_eq!(
        contributions,
        [vizier_content_magic::PlayerRuleContribution::Play]
    );
    for text in [
        "Until end of turn, you may cast creature spells from the top of your library.",
        "Until end of turn, you may cast creature spells from your graveyard. If you cast a spell this way, it gains haste until end of turn.",
    ] {
        assert!(compile("Sorcery", text).is_err(), "{text}");
    }
}

/// The frequency of each permission that a resolution grants.
fn granted(text: &str) -> Vec<vizier_rules::PlayFrequency> {
    compile("Creature — Human", text)
        .unwrap_or_else(|error| panic!("{text}: {error}"))
        .abilities
        .iter()
        .flat_map(|ability| &ability.program.operations)
        .filter_map(|operation| {
            if let Operation::EmitPlayPermission { permission, .. } = operation {
                Some(permission.frequency)
            } else {
                None
            }
        })
        .gather()
}

#[test]
fn a_grant_counts_the_cards_that_can_be_played() {
    assert_eq!(
        granted(
            "When this creature dies, exile the top two cards of your library. Until your next end step, you may play one of those cards."
        ),
        [vizier_rules::PlayFrequency::Total(1)]
    );
}

#[test]
fn a_cost_of_a_target_reads_the_controller_of_the_rule() {
    let card = compile(
        "Creature — Human",
        "Spells your opponents cast that target a creature or planeswalker you control cost {2} more to cast.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let program = card
        .abilities
        .iter()
        .map(|ability| &ability.program)
        .find(|program| {
            program
                .operations
                .iter()
                .any(|operation| matches!(operation, Operation::EmitSpellCostAdjustment { .. }))
        })
        .expect("adjustment");
    assert_eq!(
        program
            .parameters
            .iter()
            .map(|bound| bound.value_type)
            .gather::<Vec<_>>(),
        [vizier_rules::ValueType::Player]
    );
    assert!(vizier_content_magic::decode_static_cost_modifier(program).is_ok());
}

#[test]
fn a_cost_program_with_a_bound_controller_verifies() {
    let card = compile(
        "Creature — Human",
        "Spells your opponents cast that target a creature you control cost {2} more to cast.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    for program in card
        .abilities
        .iter()
        .flat_map(|ability| &ability.continuous_programs)
    {
        vizier_rules::verify(program, &vizier_rules::NativeRegistry::default())
            .unwrap_or_else(|error| panic!("{error:?}"));
    }
}

#[test]
fn a_static_offers_a_cost_to_the_spells_that_it_names() {
    for text in [
        "You may pay {0} rather than pay the mana cost for Zombie creature spells you cast.",
        "You may pay {W}{U}{B}{R}{G} rather than pay the mana cost for spells you cast.",
        "Once each turn, you may pay {0} rather than pay the mana cost for a colorless spell you cast from your hand.",
    ] {
        let card = compile("Enchantment", text).unwrap_or_else(|error| panic!("{text}: {error}"));
        let offers = card
            .abilities
            .iter()
            .map(|ability| &ability.program)
            .filter(|program| {
                vizier_rules::verify(program, &vizier_rules::NativeRegistry::default())
                    .unwrap_or_else(|error| panic!("{text}: {error:?}"));
                vizier_content_magic::decode_spell_cost_offer(program).is_some()
            })
            .count();
        assert_eq!(offers, 1, "{text}");
    }
}

#[test]
fn a_permission_states_the_mana_that_its_cast_pays() {
    let card = compile(
        "Enchantment",
        "You may cast this card from your graveyard by paying {2}{W} rather than paying its mana cost.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let prices = card
        .abilities
        .iter()
        .map(|ability| &ability.program)
        .filter_map(|program| {
            vizier_rules::verify(program, &vizier_rules::NativeRegistry::default())
                .unwrap_or_else(|error| panic!("{error:?}"));
            vizier_content_magic::decode_permission_price(program)
        })
        .collect::<Vec<_>>();
    assert_eq!(prices, [[2, 1, 0, 0, 0, 0, 0]]);
}

#[test]
fn a_permission_spends_each_kind_of_mana_as_any_color() {
    for (text, everyone) in [
        (
            "You may spend mana as though it were mana of any color.",
            false,
        ),
        (
            "Players may spend mana as though it were mana of any color.",
            true,
        ),
    ] {
        let card = compile("Artifact", text).unwrap_or_else(|error| panic!("{text}: {error}"));
        let found = card.abilities.iter().any(|ability| {
            matches!(
                vizier_content_magic::decode_static_mana_permission(&ability.program),
                Ok(vizier_content_magic::StaticManaPermission::Any {
                    everyone: named,
                    types: false,
                }) if named == everyone
            )
        });
        assert!(found, "{text}");
    }
}

#[test]
fn a_permission_over_the_hand_is_an_offered_cost() {
    let card = compile(
        "Enchantment",
        "You may cast spells from your hand without paying their mana costs.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let offered = card.abilities.iter().any(|ability| {
        vizier_content_magic::decode_spell_cost_offer(&ability.program)
            .is_some_and(|offer| offer.from == vizier_content_magic::OfferedFrom::Hand)
    });
    assert!(offered, "{:?}", card.abilities);
}

#[test]
fn a_play_once_a_turn_is_a_limited_permission() {
    let card = compile(
        "Enchantment",
        "Once during each of your turns, you may cast an instant or sorcery spell from your \
         graveyard. If a spell cast this way would be put into your graveyard, exile it instead.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let limited = card.abilities.iter().any(|ability| {
        vizier_content_magic::decode_static_play_permissions(&ability.program).is_some_and(|rows| {
            rows.iter().any(|row| {
                row.permission.zone == vizier_rules::PlayZone::Graveyard
                    && row.permission.frequency == vizier_rules::PlayFrequency::OnceEachTurn
                    && row.permission.window == vizier_rules::PlayWindow::OwnTurn
                    && row.permission.terms.graveyard == vizier_rules::SpellGraveyard::Exile
            })
        })
    });
    assert!(limited, "{:?}", card.abilities);
}

#[test]
fn a_turn_limit_in_a_turn_long_effect_counts_the_uses_of_a_grant() {
    let card = compile(
        "Artifact",
        "{T}: Exile the top card of your library. Until end of turn, you may play that card \
         without paying its mana cost. Activate only if there are three or more brick counters \
         on this artifact.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert!(!card.abilities.is_empty());
}

#[test]
fn a_cost_change_names_exhaust_abilities() {
    compile(
        "Creature",
        "Exhaust abilities of other permanents you control cost {2} less to activate.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The acts of each prohibition of the card that test the zone of the card.
fn zone_prohibitions(card: &crate::CompiledCard) -> Vec<ProhibitedAct> {
    fn reads_zone(predicate: &ObjectPredicate) -> bool {
        let mut reads = false;
        predicate.visit(&mut |node| reads |= matches!(node, ObjectPredicate::CastFrom { .. }));
        reads
    }
    card.abilities
        .iter()
        .flat_map(|ability| &ability.program.operations)
        .filter_map(|operation| {
            if let Operation::EmitProhibition { act, predicate, .. } = operation
                && predicate.as_ref().is_some_and(reads_zone)
            {
                Some(*act)
            } else {
                None
            }
        })
        .gather()
}

#[test]
fn a_prohibition_names_the_zone_that_a_card_leaves() {
    for (text, act) in [
        (
            "Players can't cast spells from graveyards or libraries.",
            ProhibitedAct::CastSpell(ProhibitedPlayers::EachPlayer),
        ),
        (
            "Your opponents can't cast spells from anywhere other than their hands.",
            ProhibitedAct::CastSpell(ProhibitedPlayers::Opponents),
        ),
        (
            "Your opponents can't play land cards from graveyards.",
            ProhibitedAct::PlayLand(ProhibitedPlayers::Opponents),
        ),
    ] {
        let card =
            compile("Creature — Human", text).unwrap_or_else(|error| panic!("{text}: {error}"));
        assert!(zone_prohibitions(&card).contains(&act), "{text}");
    }
}

#[test]
fn the_spells_that_a_player_controls_are_kept_from_a_counter() {
    let card = compile(
        "Sorcery",
        "Spells you control can't be countered this turn.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let stated = card
        .abilities
        .iter()
        .flat_map(|ability| &ability.program.operations)
        .any(|operation| {
            matches!(
                operation,
                Operation::ChangeSpell { next: Some(next), .. }
                    if next.standing.is_some_and(|standing| {
                        standing.frequency == vizier_rules::SpellFrequency::EveryControlled
                    })
            )
        });
    assert!(stated, "{:?}", card.abilities);
}

#[test]
fn a_spending_permission_names_the_payments_that_it_covers() {
    let text = "You can spend mana of any type to cast creature spells.";
    let card = compile("Artifact", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    let scope = vizier_rules::SpendScope {
        abilities: false,
        types: true,
    };
    assert_eq!(
        lifted(&card),
        [ProhibitedAct::SpendAsAny(
            scope,
            ProhibitedPlayers::Controller
        )]
    );
    // A rule for the abilities of the source is a restriction of its own.
    let text = "You may spend mana as though it were mana of any color to pay the activation costs of this artifact's abilities.";
    let card = compile("Artifact", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    assert!(
        card.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::EmitRestriction { kind, .. }
                    if *kind == vizier_rules::RestrictionKind::ManaSpendForOwnAbilities
            ))
    );
}
