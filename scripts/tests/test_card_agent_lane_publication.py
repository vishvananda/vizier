"""Discovery shim for shared lane-publication fixtures."""

import unittest
from card_agent_fixtures import LANE_PUBLICATION

globals().update({name: value for name, value in vars(LANE_PUBLICATION).items() if not name.startswith("__")})

if __name__ == "__main__":
    unittest.main()
