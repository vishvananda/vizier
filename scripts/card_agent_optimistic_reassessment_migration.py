"""Compatibility alias for reassessment migration."""

import sys
from card_agent_optimistic_reassessment_transport import MIGRATION

sys.modules[__name__] = MIGRATION
