"""Compatibility alias for reassessment admission."""

import sys
from card_agent_optimistic_reassessment_transport import ADMISSION

sys.modules[__name__] = ADMISSION
