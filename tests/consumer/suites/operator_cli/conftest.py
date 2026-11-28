"""Fixtures of the operator CLI suite (AZ-3815) besides `fresh_install` (suites/conftest.py)."""
import pytest


@pytest.fixture
def production_intervals(fresh_install):
    """A fresh install whose api runs the janitors at their product default intervals (e2e-ctl `api-variant`
    `production-intervals`; the stack shortens GC, scrub, job reap, derived and account delete for its other suites).
    Afterwards the api is recreated as the stack defines it, before `fresh_install` restores the golden snapshot (a
    restore restarts the container it finds, variant and all)."""
    try:
        fresh_install.call("api-variant", variant="production-intervals")
        yield fresh_install
    finally:  # also when the switch itself failed half-way: no later suite may inherit the variant
        fresh_install.call("api-variant", variant="default")
