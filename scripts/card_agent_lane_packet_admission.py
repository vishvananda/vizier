"""Compatibility alias for the packet admission policy."""

import sys
from card_agent_lane_admission import PACKET

sys.modules[__name__] = PACKET
