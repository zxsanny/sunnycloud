---
loop: 23
branch: loop/23-office-editors
---
# Code highlighting by file type; HTML, SVG, XML and JS open as source

**Task**: AZ-4770_code_highlighting
**Name**: Code highlighting by file type; HTML, SVG, XML and JS open as source
**Complexity**: 3 points
**Dependencies**: AZ-4769
**Component**: 16 web_app
**Tracker**: AZ-4770
**Epic**: AZ-4763

## Problem
Code is shown without colours, and HTML, SVG, XML and JS cannot be opened (owner, 2026-12-23).

## Acceptance Criteria
**AC-1**: JS, TS, HTML, CSS, SVG, XML, Python, bash, PowerShell, JSON, YAML, SQL and Markdown are coloured by our design tokens, in the light and the dark theme.
**AC-2**: .cmd and .bat are coloured by a small word list of ours.
**AC-3**: A `.txt` file and an unknown type open without colours.
**AC-4**: An HTML or SVG file with a script opens as text; the script does not run and nothing of it is rendered.
**AC-5**: A language is downloaded only when such a file is opened.

## Constraints
`_docs/02_task_plans/office-editors/decisions.md` and `feature-description.md` (Fit decisions).

## Out of scope
Completion, error checking, preview.
