//! Creatures tapped for convoke are payment sources for one cast, not mana abilities.

use super::super::in_flight::InFlightSubject;
use super::{MagicEngine, ManaAbilityActivation};
use crate::state::{
    ManaExpiry, ManaKind, ManaUnit, ObjectReference, ObjectRole, PaymentRecord, ZoneKind,
};
use vizier_core::{EventSeq, PlayerId};

pub(super) const CONVOKE_ORDINAL: u32 = u32::MAX;
const CONVOKE_PAYMENT_EVENT: EventSeq = EventSeq(u64::MAX);

pub(in crate::game) const fn is_convoke(activation: ManaAbilityActivation) -> bool {
    activation.ability_ordinal == CONVOKE_ORDINAL
}

pub(in crate::game) const fn is_tapping(activation: ManaAbilityActivation) -> bool {
    is_convoke(activation)
        || super::improvise::is_improvise(activation)
        || super::waterbend::is_waterbend(activation)
}

pub(in crate::game) const fn is_convoke_unit(unit: &ManaUnit) -> bool {
    unit.produced_by.0 == CONVOKE_PAYMENT_EVENT.0 && matches!(unit.expires, ManaExpiry::Never)
}

pub(super) fn available(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
) -> Vec<ManaAbilityActivation> {
    let InFlightSubject::Cast(spell) = subject else {
        return Vec::new();
    };
    let Some(definition) = engine.card_definition(spell) else {
        return Vec::new();
    };
    if !engine.pack.has_keyword(definition, "Convoke")
        && !crate::game::spell_change::grants_while_cast(
            engine,
            player,
            subject,
            &vizier_rules::SpellAbility::Convoke,
        )
    {
        return Vec::new();
    }
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|source| {
            engine.controller(*source) == Some(player)
                && engine.is_current_creature(*source)
                && engine.state.objects().get(*source).is_some_and(|object| {
                    matches!(&object.role, ObjectRole::Permanent(value) if !value.tapped && !value.phased_out)
                })
        })
        .flat_map(|source| {
            let mut choices = vec![ManaAbilityActivation {
                source,
                ability_ordinal: CONVOKE_ORDINAL,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            }];
            if let Ok(current) = engine.current_characteristics_shared(source) {
                for (color, kind) in [
                    (vizier_content_magic::ManaColor::White, ManaKind::White),
                    (vizier_content_magic::ManaColor::Blue, ManaKind::Blue),
                    (vizier_content_magic::ManaColor::Black, ManaKind::Black),
                    (vizier_content_magic::ManaColor::Red, ManaKind::Red),
                    (vizier_content_magic::ManaColor::Green, ManaKind::Green),
                ] {
                    if current.colors.contains(color) {
                        choices.push(ManaAbilityActivation {
                            source,
                            ability_ordinal: CONVOKE_ORDINAL,
                            mana_kind: Some(kind.into()),
                            sacrifice: None,
                            counters_removed: None,
                        });
                    }
                }
            }
            choices
        })
        .collect()
}

pub(in crate::game) fn unit(activation: ManaAbilityActivation) -> ManaUnit {
    if super::improvise::is_improvise(activation) {
        return super::improvise::unit(activation);
    }
    if super::waterbend::is_waterbend(activation) {
        return super::waterbend::unit(activation);
    }
    ManaUnit {
        kind: activation
            .mana_kind
            .and_then(crate::state::ManaPick::kind)
            .unwrap_or(ManaKind::Colorless),
        amount: 1_i64.into(),
        source: ObjectReference::Live(activation.source),
        produced_by: CONVOKE_PAYMENT_EVENT,
        restrictions: Vec::new(),
        riders: Vec::new(),
        snow: false,
        cast_only: None,
        expires: ManaExpiry::Never,
    }
}

/// The creatures that the payment taps for convoke, before the payment drops
/// their entries.
pub(in crate::game) fn convokers(record: &PaymentRecord) -> Vec<ObjectReference> {
    record
        .payments
        .iter()
        .filter(|entry| entry.produced_by == CONVOKE_PAYMENT_EVENT)
        .filter_map(|entry| {
            if let crate::state::RulesSource::Object(creature) = &entry.source {
                Some(creature.clone())
            } else {
                None
            }
        })
        .collect()
}

pub(in crate::game) fn finalize_payment(record: &mut PaymentRecord) {
    // Tapping for convoke pays a cost without spending mana. Preserve its tap
    // events, but exclude the planner's temporary units from mana history.
    record
        .payments
        .retain(|payment| payment.produced_by != CONVOKE_PAYMENT_EVENT);
}

#[cfg(test)]
pub(in crate::game) mod tests {
    use super::*;
    use crate::{CardPack, state::StackChoices};
    use vizier_core::{MatchId, ObjectId};

    const CARDS: &str = concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000c101","name":"Convoke Test Spell","layout":"normal","mana_cost":"{2}{W}","type_line":"Creature — Human","oracle_text":"Convoke","keywords":["Convoke"],"power":"2","toughness":"2"}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000c102","name":"Ordinary Test Spell","layout":"normal","mana_cost":"{2}{W}","type_line":"Creature — Human","oracle_text":"","power":"2","toughness":"2"}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000c103","name":"White Helper","layout":"normal","type_line":"Creature — Human","oracle_text":"","colors":["W","U","B","R","G"],"power":"1","toughness":"1"}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000c104","name":"Blue Helper","layout":"normal","type_line":"Creature — Human","oracle_text":"","colors":["U"],"power":"1","toughness":"1"}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000c105","name":"Colorless Helper","layout":"normal","type_line":"Artifact Creature — Construct","oracle_text":"","power":"1","toughness":"1"}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000c106","name":"Six-Cost Convoke Spell","layout":"normal","mana_cost":"{6}","type_line":"Artifact Creature — Golem","oracle_text":"Convoke","keywords":["Convoke"],"power":"2","toughness":"2"}"#,
    );

    fn setup() -> (MagicEngine, ObjectId, ObjectId, [ObjectId; 3]) {
        let pack = CardPack::from_json_lines(CARDS).expect("convoke cards");
        let definitions = [
            "Convoke Test Spell",
            "Ordinary Test Spell",
            "White Helper",
            "Blue Helper",
            "Colorless Helper",
            "Six-Cost Convoke Spell",
        ]
        .map(|name| pack.id_for_name(name).expect("definition"));
        let mut engine = MagicEngine::new_with_opening_hands(
            MatchId(*b"convoke-payment1"),
            [29; 32],
            pack,
            [
                (PlayerId(1), definitions.to_vec()),
                (PlayerId(2), definitions.to_vec()),
            ],
            definitions.len(),
        )
        .expect("engine");
        let in_hand = |engine: &MagicEngine, index: usize| {
            *engine
                .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
                .iter()
                .find(|object| engine.card_definition(**object) == Some(definitions[index]))
                .expect("hand card")
        };
        let convoke = in_hand(&engine, 0);
        let ordinary = in_hand(&engine, 1);
        let mut helpers = [
            in_hand(&engine, 2),
            in_hand(&engine, 3),
            in_hand(&engine, 4),
        ];
        for helper in &mut helpers {
            *helper = crate::game::tests::instance_isolation::move_card(
                &mut engine,
                *helper,
                ZoneKind::Battlefield,
            );
        }
        (engine, convoke, ordinary, helpers)
    }

    pub(in crate::game) fn assert_convoke_plan_uses_colored_and_generic_creatures_but_ordinary_spell_cannot()
     {
        let (engine, convoke, _ordinary, helpers) = setup();
        let ordinary_never = ManaUnit {
            kind: ManaKind::Colorless,
            amount: 1_i64.into(),
            source: ObjectReference::Live(helpers[0]),
            produced_by: EventSeq(1),
            restrictions: Vec::new(),
            riders: Vec::new(),
            snow: false,
            cast_only: None,
            expires: ManaExpiry::Never,
        };
        assert!(!is_convoke_unit(&ordinary_never));
        assert!(
            super::super::super::mana::spend_mana(
                &[ordinary_never],
                &[crate::state::ManaRequirement::Colorless(1_i64.into())],
                &super::super::super::mana::ManaSpendKind::Spell(Vec::new().into()),
                &super::super::super::mana::ManaSpendPermissions::default(),
                super::super::super::mana::UnlimitedMana::default(),
            )
            .is_some(),
            "ordinary unexpiring mana still pays a colorless symbol"
        );
        let convoke_unit = unit(ManaAbilityActivation {
            source: helpers[0],
            ability_ordinal: CONVOKE_ORDINAL,
            mana_kind: None,
            sacrifice: None,
            counters_removed: None,
        });
        assert!(
            super::super::super::mana::spend_mana(
                &[convoke_unit],
                &[crate::state::ManaRequirement::Generic(1_i64.into())],
                &super::super::super::mana::ManaSpendKind::ActivatedAbility(Vec::new().into()),
                &super::super::super::mana::ManaSpendPermissions::default(),
                super::super::super::mana::UnlimitedMana::default(),
            )
            .is_none(),
            "convoke cannot pay the cost of a mana ability"
        );
        let subject = InFlightSubject::Cast(convoke);
        let requirements = engine
            .requirements_for_subject(subject, &StackChoices::default())
            .expect("cost");
        let plan = engine
            .auto_pay_plan_for_subject_with_selected(PlayerId(1), subject, &requirements, &[])
            .expect("convoke pays");
        assert_eq!(plan.len(), 3);
        assert!(plan.iter().all(|source| is_convoke(*source)));
        assert_eq!(
            plan.iter()
                .filter(|source| source.source == helpers[0]
                    && source.mana_kind == Some(ManaKind::White.into()))
                .count(),
            1
        );
        assert!(
            plan.iter()
                .any(|source| source.source == helpers[2] && source.mana_kind.is_none())
        );
        let (mut partial_engine, partial_spell, ordinary, partial_helpers) = setup();
        partial_engine
            .state
            .instances
            .get_mut(partial_engine.state.root_game)
            .expect("game")
            .players
            .get_mut(&PlayerId(1))
            .expect("player")
            .mana = [(ManaKind::White, 1_i64), (ManaKind::Green, 1_i64)]
            .into_iter()
            .map(|(kind, amount)| ManaUnit {
                kind,
                amount: amount.into(),
                source: ObjectReference::Live(partial_helpers[0]),
                produced_by: EventSeq(1),
                restrictions: Vec::new(),
                riders: Vec::new(),
                snow: false,
                cast_only: None,
                expires: ManaExpiry::Step,
            })
            .collect();
        let partial_subject = InFlightSubject::Cast(partial_spell);
        let partial_cost = partial_engine
            .requirements_for_subject(partial_subject, &StackChoices::default())
            .expect("partial cost");
        let partial = partial_engine
            .auto_pay_plan_for_subject_with_selected(
                PlayerId(1),
                partial_subject,
                &partial_cost,
                &[],
            )
            .expect("one convoke creature pays after partial mana");
        assert_eq!(partial.len(), 1);
        let ordinary_subject = InFlightSubject::Cast(ordinary);
        let ordinary_cost = partial_engine
            .requirements_for_subject(ordinary_subject, &StackChoices::default())
            .expect("ordinary cost");
        assert!(
            partial_engine
                .auto_pay_plan_for_subject_with_selected(
                    PlayerId(1),
                    ordinary_subject,
                    &ordinary_cost,
                    &[]
                )
                .is_none()
        );

        let (mut six_engine, _, _, six_helpers) = setup();
        let six_definition = six_engine
            .pack
            .id_for_name("Six-Cost Convoke Spell")
            .expect("six-cost card");
        let six_spell = *six_engine
            .objects_in(six_engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .iter()
            .find(|object| six_engine.card_definition(**object) == Some(six_definition))
            .expect("six-cost spell in hand");
        six_engine
            .state
            .instances
            .get_mut(six_engine.state.root_game)
            .expect("game")
            .players
            .get_mut(&PlayerId(1))
            .expect("player")
            .mana = vec![ManaUnit {
            kind: ManaKind::Green,
            amount: 5_i64.into(),
            source: ObjectReference::Live(six_helpers[0]),
            produced_by: EventSeq(1),
            restrictions: Vec::new(),
            riders: Vec::new(),
            snow: false,
            cast_only: None,
            expires: ManaExpiry::Step,
        }];
        let six_subject = InFlightSubject::Cast(six_spell);
        let six_cost = six_engine
            .requirements_for_subject(six_subject, &StackChoices::default())
            .expect("six-cost requirement");
        let mut direct_pool = six_engine.player(PlayerId(1)).expect("player").mana.clone();
        direct_pool.push(unit(ManaAbilityActivation {
            source: six_helpers[0],
            ability_ordinal: CONVOKE_ORDINAL,
            mana_kind: None,
            sacrifice: None,
            counters_removed: None,
        }));
        assert!(
            super::super::super::mana::spend_mana(
                &direct_pool,
                &six_cost,
                &six_engine.mana_spend_kind(six_spell),
                &six_engine.mana_spend_permissions_for_subject(PlayerId(1), six_subject),
                six_engine.unlimited_mana_for(PlayerId(1))
            )
            .is_some(),
            "one convoke unit and five mana pay six generic"
        );
        let six_plan = six_engine
            .auto_pay_plan_for_subject_with_selected(PlayerId(1), six_subject, &six_cost, &[])
            .expect("five mana and a creature pay a six-cost convoke spell");
        assert_eq!(six_plan.len(), 1);
    }
}
