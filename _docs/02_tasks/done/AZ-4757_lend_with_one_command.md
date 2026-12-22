---
loop: 22
branch: dev
---
# Lend a disk with one command

**Task**: AZ-4757_lend_with_one_command
**Name**: Lend a disk with one command
**Description**: The Account page gives one command that downloads the setup, asks for folder and size, and joins.
**Complexity**: 3 points
**Dependencies**: AZ-4743, AZ-4752
**Component**: 16 web_app, deploy
**Tracker**: AZ-4757
**Epic**: AZ-4473

## Problem
A person who lends a disk gets a file by hand, unpacks it, edits a command and types a code (owner, 2026-12-22: "is it possible to simplify the whole operation?").

## Acceptance Criteria
**AC-1**: The page shows one command, and nothing else to copy; run on a Linux computer with Docker it asks only for the folder and the size, then the computer is joined.
**AC-2**: The site serves `/lend/lend.sh` and the packed program; a missing file is 404, never the web app's page.
**AC-3**: Every deploy packs the file from the release it starts.
**AC-4**: A computer that cannot lend (no Docker, no right to use it, root, another processor) is told what to do before anything is downloaded or created.

## Decision
The command carries the join code. It works once and for 15 minutes, and it travels in the environment, not in the arguments that other accounts of the computer can read. It stays in the shell history, where it is worthless after use. Before, the code was typed by hand.

## Out of scope
Windows and macOS, computers without Docker, updating a joined computer by itself.
