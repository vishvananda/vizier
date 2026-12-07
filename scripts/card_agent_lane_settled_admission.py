"""Compatibility alias for the settled-cohort admission policy."""

import sys
from card_agent_lane_admission import SETTLED

sys.modules[__name__] = SETTLED
