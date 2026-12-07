"""Compatibility alias for the empty-cohort admission policy."""

import sys
from card_agent_lane_admission import EMPTY

sys.modules[__name__] = EMPTY
