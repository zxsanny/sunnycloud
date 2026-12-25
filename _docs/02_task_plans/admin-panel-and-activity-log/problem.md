---
loop: 42
branch: dev
---
# Administrators see who did what

An administrator has a web admin page and no view of what happened. The server records security events with ids only;
only its command line shows them.

## Outcome
An "Activity" tab tells it in plain sentences, and everyone can read what administrators see. A person's account can be
deleted in the web app.

## Code sections / UI locations for this loop
Components 07 admin, 11 http_api, 16 web_app (admin page, Account page), 12 operator_cli; helper audit log. (from the queue item)

## Acceptance checks
An admin reads the activity log in the web panel; a non-admin cannot. The rest is in AZ-4844 to AZ-4847.

## Constraints
- The log stays append-only and holds ids and codes only, no names, emails or paths.
- What people do with their own files is neither recorded nor shown (D86).

## Flagged concerns

| concern | policy/owner | status | severity |
|---------|--------------|--------|----------|
| Administrators see other people's activity | D86, D87; every person is told on the Account page | accepted by the owner | high |
| A browser session can erase another person's files | D88; name typed, last admin refused, recorded | accepted by the owner | high |
