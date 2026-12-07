"""Compatibility alias for reassessment receipts."""

import sys
from card_agent_optimistic_reassessment_contract import RECEIPT

sys.modules[__name__] = RECEIPT
