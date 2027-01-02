use super::CardPack;

impl CardPack {
    pub(crate) fn has_state_triggers(&self) -> bool {
        self.flags.has_state_triggers()
    }

    pub(crate) fn watches_any_player_action(&self) -> bool {
        self.flags.watches_any_player_action()
    }

    pub(crate) fn watches_player_action(&self, action: vizier_content_magic::PlayerAction) -> bool {
        self.flags.watches_player_action(action)
    }

    pub(crate) fn reveals_first_draws(&self) -> bool {
        self.flags.reveals_first_draws()
    }

    pub(crate) fn watches_object_acts(&self) -> bool {
        self.flags.watches_object_acts()
    }

    pub(crate) fn watches_object_happenings(&self) -> bool {
        self.flags.watches_object_happenings()
    }

    /// Whether a trigger counts the events of a turn of a player.
    pub(crate) fn counts_turn_events(&self) -> bool {
        self.flags.counts_turn_events()
    }

    pub(crate) fn records_noncombat_damage(&self) -> bool {
        self.flags.records_noncombat_damage()
    }

    pub(crate) fn watches_arrival_causes(&self) -> bool {
        self.flags.watches_arrival_causes()
    }

    pub(crate) fn watches_face_up_changes(&self) -> bool {
        self.flags.watches_face_up_changes()
    }

    pub(crate) fn watches_tap_ordinals(&self) -> bool {
        self.flags.watches_tap_ordinals()
    }

    /// Whether a program asks who put counters on a permanent this turn.
    pub(crate) fn watches_counter_actors(&self) -> bool {
        self.flags.watches_counter_actors()
    }

    pub(crate) fn watches_counter_placement(&self) -> bool {
        self.flags.watches_counter_placement()
    }

    pub(crate) fn watches_land_plays(&self) -> bool {
        self.flags.watches_land_plays()
    }

    /// Whether a static ability changes how often abilities trigger.
    pub(crate) fn has_trigger_rules(&self) -> bool {
        self.flags.has_trigger_rules()
    }
    /// Whether a card of the release states a rule about graveyard cards.
    pub(crate) fn forbids_damage_prevention(&self) -> bool {
        self.flags.forbids_damage_prevention()
    }

    pub(crate) fn rules_graveyard_cards(&self) -> bool {
        self.flags.rules_graveyard_cards()
    }

    /// Whether a static rule can give a spell a triggered ability.
    pub(crate) fn links_spell_triggers(&self) -> bool {
        self.flags.links_spell_triggers()
    }

    /// Whether a conjured card can be a duplicate of any card of the release.
    pub(crate) fn conjures_duplicates(&self) -> bool {
        self.flags.conjures_duplicates()
    }

    /// Whether an ability reads how much excess damage an object was dealt.
    pub(crate) fn records_excess_amounts(&self) -> bool {
        self.flags.records_excess_amounts()
    }

    /// Whether an ability counts excess damage.
    pub(crate) fn watches_excess_damage(&self) -> bool {
        self.flags.watches_excess_damage()
    }

    pub(crate) fn has_limited_departure_observers(&self) -> bool {
        self.flags.has_limited_departure_observers()
    }
    pub(crate) fn tracks_attack_eligibility(&self) -> bool {
        self.flags.tracks_attack_eligibility()
    }

    /// Whether a program counts this turn's moves, so their facts are kept.
    pub(crate) fn tracks_moves(&self) -> bool {
        self.flags.tracks_moves()
    }

    /// Whether a program asks the name of a permanent that left the
    /// battlefield, so that departure records keep names.
    pub(crate) fn tracks_departed_names(&self) -> bool {
        self.flags.tracks_departed_names()
    }

    /// Whether a count of moves asks for the keywords of the permanents, or
    /// whether they were modified.
    pub(crate) fn keeps_moved_traits(&self) -> bool {
        self.flags.keeps_moved_traits()
    }

    /// Whether a program reads the payment of a permanent's spell.
    pub(crate) fn tracks_casting_mana(&self) -> bool {
        self.flags.tracks_casting_mana()
    }

    /// Whether a permanent has a printed ability that triggers as its
    /// controller loses it.
    pub(crate) fn watches_control_loss(&self) -> bool {
        self.flags.watches_control_loss()
    }

    /// Whether a program reads which creatures convoked a spell.
    pub(crate) fn records_convokers(&self) -> bool {
        self.flags.records_convokers()
    }

    pub(crate) fn records_cast_origins(&self) -> bool {
        self.flags.records_cast_origins()
    }

    /// Whether a program asks for the sources of a permanent's payment.
    pub(crate) fn tracks_casting_mana_sources(&self) -> bool {
        self.flags.tracks_casting_mana_sources()
    }

    /// Whether a program counts the resolutions of its ability.
    pub(crate) fn tracks_ability_resolutions(&self) -> bool {
        self.flags.tracks_ability_resolutions()
    }

    /// Whether a program reads a total of the whole game.
    pub(crate) fn reads_game_totals(&self) -> bool {
        self.flags.reads_game_totals()
    }

    /// Whether a program reads what a player did this turn.
    pub(crate) fn tracks_player_acts(&self) -> bool {
        self.flags.tracks_player_acts()
    }

    pub(crate) fn looks_at_exile_record(&self) -> bool {
        self.flags.looks_at_exile_record()
    }

    pub(crate) fn looks_at_face_down_creatures(&self) -> bool {
        self.flags.looks_at_face_down_creatures()
    }

    pub(crate) fn has_static_control_sources(&self) -> bool {
        self.flags.has_static_control_sources()
    }

    pub(crate) fn tracks_control_acquisition(&self) -> bool {
        self.flags.tracks_control_acquisition()
    }
}
