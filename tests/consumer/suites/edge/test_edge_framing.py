"""AZ-4021 AC-3 (NFT-SEC-07 step 6, AC-57): a page on another origin that frames the device approval page is blocked by
`frame-ancestors 'none'`. Only a browser enforces the directive: the header itself is checked by AC-1
(test_edge_spa_csp.py)."""
import pytest


@pytest.mark.not_run("NO-SERVICE", "needs a real browser: the consumer image has none and the `web` profile with its "
                     "browser container (AZ-3950) does not exist yet")
def test_a_cross_origin_frame_of_the_device_approval_page_is_blocked():
    raise AssertionError("must not run: the not_run marker skips this test")
