semantic_tags! {
    crate::native::NativeDomain::Procedures;
    legacy {
        EFFECT_REORDER_LIBRARY_TOP_THEN_MAY_SHUFFLE = 95;
        EFFECT_REANIMATE_ATTACHED_CREATURE_CARD = 96;
        EFFECT_LINKED_CREATURE_SACRIFICE = 97;
        EFFECT_DESTROY_ATTACHED_LAND_THEN_MAY_REATTACH_SOURCE = 98;
        EFFECT_CONDITIONAL_SOURCE_GRAVEYARD_RETURN = 99;
        EFFECT_PARTITION_DEFENDERS_AND_RESTRICT_BLOCKS = 100;
        EFFECT_REPLACE_BLOCK_DECLARATION_WITH_RANDOM_PILES = 101;
        EFFECT_CONTROL_PLAYER_TO_PLAY_CHOSEN_HAND_CARD = 102;
        EFFECT_EQUALIZE_LANDS_HANDS_CREATURES = 103;
        EFFECT_CAST_ELIGIBLE_CREATURE_FACE_DOWN = 110;
    }
    extensions {
        EFFECT_CHOOSE_VALUE = 196;
        EFFECT_PLAY_SUBGAME = 190;
        EFFECT_SELECTED_PLAYERS_LOSE_LIFE_FRACTION = 191;
        EFFECT_REORDER_REGION_TOP = 111;
        EFFECT_MAY_SHUFFLE_TARGET_LIBRARY = 112;
        EFFECT_MOVE_ATTACHED_OBJECT = 124;
        EFFECT_SACRIFICE_BOUND_OBJECT = 125;
        EFFECT_MAY_CAST_CREATURE_CARD_FACE_DOWN = 128;
        EFFECT_MILL = 130;
        EFFECT_CONSULT_LIBRARY_FOR_NAMED_CARD = 233;
        EFFECT_LINKED_OBJECT_CONTROL_LOSS_SACRIFICE = 227;
        EFFECT_CHOOSE_TARGET_PLAYER_HAND_CARDS_IN_CHOSEN_ORDER = 234;
        EFFECT_CHOOSE_REPEATED_OPPONENT_GRAVEYARD_CARD = 235;
        ACTIVATION_SOURCE_EXILE_COST = 159;
        EFFECT_CHOOSE_TOP_REGION_OBJECT_TO_REGION_AND_REORDER = 219;
        EFFECT_RETURN_CAPTURED_OBJECT_AND_WATCH_CONTROL_LOSS = 221;
        EFFECT_PERMANENT_COUNT_PARITY = 238;
        EFFECT_COIN_FLIP_LIFE_STAKES = 239;
        EFFECT_EXILE_TARGET_LINKED_TO_SOURCE = 248;
        EFFECT_REVEAL_HAND_AND_DISCARD_RANDOM_CREATURE = 249;
    }
    extended {
        // 7061 belonged to the retired one-card named conjure; do not reuse.
        EFFECT_REPLACE_TOP_EXILE_GRANT = 7066;
        // 7057 belonged to the retired fixed coin batch; do not reuse.
        EFFECT_UNCALLED_OBJECT_COINS = 7060;
        // 7063 belonged to the retired linked coin series; do not reuse.
        EFFECT_MILL_UNTIL_AND_REANIMATE = 7065;
        EFFECT_MILL_ALL_AND_CHOOSE_EVEN_CREATURE = 7121;
        EFFECT_BOUNDED_PLAYER_DRAWS = 7049;
        EFFECT_PUBLIC_OBJECT_MOVE = 7080;
        EFFECT_MOVE_REGION_TOP = 7023;
        EFFECT_CIPHER_ENCODE = 360;
        EFFECT_CIPHER_CAST_COPY = 361;
        EFFECT_CLASH = 332;
        EFFECT_MAY_MOVE_REGION_CARD = 345;
        EFFECT_DEVOUR = 348;
        EFFECT_DREDGE = 365;
        EFFECT_RIOT = 366;
        EFFECT_TRIBUTE = 367;
        EFFECT_COORDINATED_TAP_LAND_DESTRUCTION = 257;
        EFFECT_RESOLVE_MADNESS = 269;
        EFFECT_RESOLVE_MIRACLE = 357;
        EFFECT_TURN_SOURCE_FACE_UP = 315;
        EFFECT_RESOLVE_REBOUND = 321;
        EFFECT_TURN_SOURCE_FACE_UP_WITH_PLUS_ONE_COUNTER = 330;
    }
}

pub(crate) mod public_choice {
    // Operand tags within the public object choice effect hash.
    pub(crate) const ACTIVE_PLAYER: u8 = 1;
    pub(crate) const SPELL_CASTER: u8 = 2;
    pub(crate) const DEFENDING_PLAYER: u8 = 3;
    pub(crate) const BATTLEFIELD_ENTRY_ACTOR: u8 = 4;
}

pub(crate) mod inspection_predicate {
    pub(crate) const CARD_TYPES: u8 = 0;
    pub(crate) const MAXIMUM_MANA_VALUE: u8 = 1;
    pub(crate) const POWER: u8 = 2;
    pub(crate) const SUBTYPE: u8 = 3;
    pub(crate) const SUPERTYPE: u8 = 4;
    pub(crate) const COLOR: u8 = 5;
    pub(crate) const ANY: u8 = 6;
    pub(crate) const CARD_PROPERTY: u8 = 7;
}

pub(crate) mod selected_library {
    // These step tags are scoped to the selected-library effect hash domain.
    pub(crate) const DOMAIN: &[u8] = b"selected-library-effects-v1";
    pub(crate) const INSPECTED_DOMAIN: &[u8] = b"inspected-library-effects-v1";
    pub(crate) const INSTRUCTION_DOMAIN: &[u8] = b"bound-library-instruction-v1";
    pub(crate) const NO_SUBTYPE_FILTER: u8 = 0;
    pub(crate) const BASIC_LAND_TYPE_FILTER: u8 = 1;
    pub(crate) const SUBTYPE_ALTERNATIVES_FILTER: u8 = 2;
    pub(crate) const NAME_FILTER: u8 = 3;
    pub(crate) const MANA_VALUE_FILTER: u8 = 4;
    pub(crate) const SELECTION_POLICY: u8 = 5;
    pub(crate) const EXCLUDE_QUALIFIERS: u8 = 6;
    pub(crate) const SEARCH_PLAYERS: u8 = 7;
    pub(crate) const STEP_PLAYER: u8 = 8;
    pub(crate) const COUNT_ANNOUNCED_X: u8 = 9;
    pub(crate) const COUNT_OBJECTS: u8 = 10;
    pub(crate) const INSPECTION_FILTER: u8 = 11;
    pub(crate) const BATTLEFIELD_ELIGIBILITY: u8 = 12;
    pub(crate) const INSPECTION_POWER: u8 = 13;
    pub(crate) const INSPECTION_PREDICATES: u8 = 14;
    pub(crate) const CONSTANT_BOUND: u8 = 1;
    pub(crate) const CHOSEN_X_BOUND: u8 = 2;
    pub(crate) const REVEAL: u8 = 1;
    pub(crate) const SHUFFLE: u8 = 2;
    pub(crate) const PLACE: u8 = 3;
    pub(crate) const MOVE: u8 = 4;
    pub(crate) const MOVE_OBSERVED_IN_LIBRARY: u8 = 5;
    pub(crate) const PLACE_OBSERVED: u8 = 6;
    pub(crate) const ORDER_REMAINDER: u8 = 7;
    pub(crate) const MOVE_ORDERED: u8 = 8;
    pub(crate) const PLACE_ORDERED: u8 = 9;
    pub(crate) const OWNERS_HAND: u8 = 1;
    pub(crate) const BATTLEFIELD: u8 = 2;
    pub(crate) const OWNERS_GRAVEYARD: u8 = 3;
    pub(crate) const EXILE: u8 = 4;
}
