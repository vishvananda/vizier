"""Discovery shim for shared reconciliation-patch fixtures."""

import unittest
from card_agent_fixtures import RECONCILIATION_PATCH

globals().update({name: value for name, value in vars(RECONCILIATION_PATCH).items() if not name.startswith("__")})

if __name__ == "__main__":
    unittest.main()
