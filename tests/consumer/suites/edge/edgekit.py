"""What the edge suite (AZ-4021) checks on Caddy's answers: the web app's policy, the API's fixed headers, raw TLS."""
import socket
import ssl
import urllib.parse

from stackkit import Browser, required_env

# 16_web_app/description.md section 5: the one policy of the web app's responses.
SPA_CSP = ("default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self' blob:; "
           "connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'; object-src 'none'")
SPA_DIRECTIVES = {
    "default-src": ["'self'"], "script-src": ["'self'", "'wasm-unsafe-eval'"], "style-src": ["'self'"],
    "img-src": ["'self'", "blob:"], "connect-src": ["'self'"], "frame-ancestors": ["'none'"], "base-uri": ["'none'"],
    "form-action": ["'self'"], "object-src": ["'none'"],
}
# Sources that name no host: a policy holding anything else names a third party.
HOSTLESS_SOURCES = {"'self'", "'none'", "'wasm-unsafe-eval'", "blob:"}
HSTS_MIN_AGE = 31_536_000


def public_host():
    return urllib.parse.urlsplit(required_env("E2E_BASE_URL")).hostname


def base_url():
    return required_env("E2E_BASE_URL")


def tls_socket(alpn=("h2", "http/1.1"), version=None, port=443):
    """A TLS connection to Caddy that trusts only the stack's root; `version` pins one TLS version."""
    context = ssl.create_default_context()
    if version is not None:
        # The client must be able to offer an old version, or a refusal would prove nothing about the server.
        context.set_ciphers("DEFAULT:@SECLEVEL=0")
        context.minimum_version = version
        context.maximum_version = version
    context.set_alpn_protocols(list(alpn))
    raw = socket.create_connection((public_host(), port), timeout=10)
    try:
        return context.wrap_socket(raw, server_hostname=public_host())
    except ssl.SSLError:
        raw.close()
        raise


def directives(policy):
    """`{directive: [sources]}` of one Content-Security-Policy value."""
    parsed = {}
    for part in policy.split(";"):
        tokens = part.split()
        if tokens:
            parsed[tokens[0].lower()] = tokens[1:]
    return parsed


def fetch(path, method="GET", browser=None, headers=None, body=None):
    """`(status, HTTPMessage, bytes)` of one request through Caddy, redirects not followed."""
    return (browser or Browser()).request_message(base_url() + path, method, body, headers)


def one_value(message, name):
    """The single value of header `name`, or `None` when the answer carries it zero times or more than once."""
    values = message.get_all(name) or []
    return values[0] if len(values) == 1 else None


def hsts_max_age(value):
    for part in (value or "").split(";"):
        key, _, number = part.strip().partition("=")
        if key.lower() == "max-age" and number.isdigit():
            return int(number)
    return None
