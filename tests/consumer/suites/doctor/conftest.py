"""Fixtures of the doctor suite (AZ-4023) besides `fresh_install` (suites/conftest.py)."""
import pytest


@pytest.fixture
def api_variant(fresh_install):
    """Recreates the api with one `tests/api-variants/doctor-*.yml` (e2e-ctl `api-variant`; a `doctor-proxy-*` variant
    also starts the fault proxy of tests/compose.doctor.yml). Afterwards the api is recreated as the stack defines it
    (which also removes the fault proxy), before `fresh_install` restores the golden snapshot."""
    def switch(name):
        fresh_install.call("api-variant", variant=name)
        return fresh_install

    try:
        yield switch
    finally:  # also when the switch itself failed half-way: no later suite may inherit the variant
        fresh_install.call("api-variant", variant="default")
