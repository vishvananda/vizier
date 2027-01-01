fn player(value: &SemanticPlayerState) -> Wired<proto::Player> {
    let participation = match value.participation {
        SemanticParticipation::Playing => PlayerParticipation::Playing,
        SemanticParticipation::Lost { event, reason } => PlayerParticipation::Lost {
            event: ids::event(event),
            reason,
        },
        SemanticParticipation::Conceded { event } => PlayerParticipation::Conceded {
            event: ids::event(event),
        },
        SemanticParticipation::Left { event } => PlayerParticipation::Left {
            event: ids::event(event),
        },
    };
    let usage = &value.turn_usage;
    Ok(proto::Player {
        id: value.id.0,
        participation: Some(encode_participation(&participation)),
        dungeon: (value.dungeon.visit.is_some() || !value.dungeon.completed.is_empty())
            .then(|| dungeon::encode_progress(&value.dungeon)),
        starting_life: value.starting_life.get(),
        life: value.life.get(),
        speed: u32::from(value.speed),
        speed_triggered_turn: value.speed_triggered_turn.map(|turn| turn.0),
        counters: encode_counters(&value.counters),
        designations: value
            .designations
            .iter()
            .map(|value| {
                if value.kind == vizier_magic::state::LAST_CHOSEN_PLAYER {
                    return Err(invalid("graph.player.last_player"));
                }
                designation(value).map(|value| encode_designation(&value))
            })
            .collect::<Wired<_>>()?,
        unlimited_mana: value.unlimited_mana,
        mana: value
            .mana
            .iter()
            .map(|unit| {
                Ok(encode_mana(&ManaUnit {
                    kind: unit.kind,
                    amount: unit.amount,
                    source: ids::reference(&unit.source)?,
                    produced_by: ids::event(unit.produced_by),
                    restrictions: unit.restrictions.clone(),
                    cast_only: unit
                        .cast_only
                        .as_ref()
                        .map(|restriction| restriction.try_map(ids::reference))
                        .transpose()?,
                    riders: unit.riders.clone(),
                    snow: unit.snow,
                    expires: unit.expires,
                }))
            })
            .collect::<Wired<_>>()?,
        outside_game: value.outside_game,
        turn_usage: Some(mtg::PlayerTurnUsage {
            turn: Some(encode_turn_id(ids::turn(usage.turn))),
            lands_played: usage.lands_played.get(),
            cards_drawn: usage.cards_drawn.get(),
            drew_in_draw_step: usage.drew_in_draw_step,
            would_draw: usage.would_draw,
            spells_cast: usage.spells_cast.get(),
            previous_turn_spells_cast: usage.previous_turn_spells_cast.get(),
            nonhand_spells_cast: usage.nonhand_spells_cast.get(),
            qualified_spells_cast: super::topology::encode_qualified_casts(
                &usage.qualified_spells_cast,
            ),
            attacks_declared: usage.attacks_declared.get(),
        }),
        failed_draw_attempts: value.failed_draw_attempts,
        opening_hand: Some(encode_opening_hand(value.opening_hand)),
    })
}

fn semantic_player(value: proto::Player, pack: &CardPack) -> Wired<SemanticPlayerState> {
    let participation =
        match decode_participation(required(value.participation, "graph.player.participation")?)? {
            PlayerParticipation::Playing => SemanticParticipation::Playing,
            PlayerParticipation::Lost { event, reason } => SemanticParticipation::Lost {
                event: ids::semantic_event(event),
                reason,
            },
            PlayerParticipation::Conceded { event } => SemanticParticipation::Conceded {
                event: ids::semantic_event(event),
            },
            PlayerParticipation::Left { event } => SemanticParticipation::Left {
                event: ids::semantic_event(event),
            },
        };
    let usage = required(value.turn_usage, "graph.player.turn_usage")?;
    let turn = decode_turn_id(usage.turn, "graph.player.turn_usage")?;
    Ok(SemanticPlayerState {
        id: PlayerId(value.id),
        participation,
        dungeon: value
            .dungeon
            .map(|progress| dungeon::decode_progress(progress, pack))
            .transpose()?
            .unwrap_or_default(),
        starting_life: value.starting_life.into(),
        life: value.life.into(),
        speed: u8::try_from(value.speed)
            .ok()
            .filter(|speed| *speed <= 4)
            .ok_or_else(|| invalid("graph.player.speed"))?,
        speed_triggered_turn: value
            .speed_triggered_turn
            .map(|turn| {
                nonzero(turn, "graph.player.speed_triggered_turn").map(vizier_magic::SemanticTurn)
            })
            .transpose()?,
        counters: decode_counters(value.counters)?,
        designations: value
            .designations
            .into_iter()
            .map(|value| {
                let record = decode_designation(value)?;
                if record.kind == vizier_magic::state::LAST_CHOSEN_PLAYER {
                    return Err(invalid("graph.player.last_player"));
                }
                semantic_designation(&record)
            })
            .collect::<Wired<_>>()?,
        unlimited_mana: value.unlimited_mana,
        mana: value
            .mana
            .into_iter()
            .map(|unit| {
                let unit = decode_mana(unit)?;
                Ok(SemanticManaUnit {
                    kind: unit.kind,
                    amount: unit.amount,
                    source: ids::semantic_reference(&unit.source)?,
                    produced_by: ids::semantic_event(unit.produced_by),
                    restrictions: unit.restrictions,
                    cast_only: unit
                        .cast_only
                        .as_ref()
                        .map(|restriction| restriction.try_map(ids::semantic_reference))
                        .transpose()?,
                    riders: unit.riders,
                    snow: unit.snow,
                    expires: unit.expires,
                })
            })
            .collect::<Wired<_>>()?,
        outside_game: value.outside_game,
        turn_usage: SemanticTurnUsage {
            turn: ids::semantic_turn(turn),
            lands_played: usage.lands_played.into(),
            cards_drawn: usage.cards_drawn.into(),
            drew_in_draw_step: usage.drew_in_draw_step,
            would_draw: usage.would_draw,
            spells_cast: usage.spells_cast.into(),
            previous_turn_spells_cast: usage.previous_turn_spells_cast.into(),
            nonhand_spells_cast: usage.nonhand_spells_cast.into(),
            qualified_spells_cast: super::topology::decode_qualified_casts(
                usage.qualified_spells_cast,
                usage.spells_cast,
            )?,
            attacks_declared: usage.attacks_declared.into(),
        },
        failed_draw_attempts: value.failed_draw_attempts,
        opening_hand: decode_opening_hand(required(
            value.opening_hand,
            "graph.player.opening_hand",
        )?)?,
    })
}

fn validate_graph_for_encoding(value: &SemanticReferenceGraph) -> Wired<()> {
    value
        .validate_library_cast_sources()
        .map_err(|_| invalid("graph.library_cast_sources"))?;
    foretell::validate(value)?;
    legend_rule::validate_bindings(value)?;
    value
        .validate_effect_copy_entry()
        .map_err(topology::validation_error)?;
    value
        .validate_entry_selection()
        .map_err(topology::validation_error)?;
    value
        .validate_retained_source_candidates()
        .map_err(topology::validation_error)?;
    visible_private::validate_order(&value.recipient_hand, &value.visible_other_hands)?;
    Ok(())
}
