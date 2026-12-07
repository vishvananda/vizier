#!/usr/bin/env python3
"""Compatibility launcher for :mod:`card_agent_global`."""

import runpy

if __name__ == "__main__":
    runpy.run_module("card_agent_global", run_name="__main__")
