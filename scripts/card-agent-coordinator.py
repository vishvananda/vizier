#!/usr/bin/env python3
"""Compatibility launcher for :mod:`card_agent_coordinator`."""

import runpy

if __name__ == "__main__":
    runpy.run_module("card_agent_coordinator", run_name="__main__")
