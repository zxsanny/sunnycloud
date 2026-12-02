# A release-looking VERSION that is not strict semver fails the web build

**Task**: AZ-4433_web_version_refuses_non_semver
**Name**: A release-looking VERSION that is not strict semver fails the web build
**Description**: A release-looking VERSION that is not strict semver fails the web build
**Complexity**: 1 points
**Dependencies**: AZ-4421
**Component**: web build
**Tracker**: AZ-4433
**Epic**: AZ-3632 (E-26)
**Ref**: backlog `web-version-refuses-non-semver-release`

The Problem, Outcome, Code sections and Acceptance checks below are the backlog item's own; the acceptance checks are this task's ACs.

## From backlog `web-version-refuses-non-semver-release`

## Problem
src/web/scripts/version.mjs:36-48: a VERSION such as `v1.2.3` or `1.2` silently keeps package.json's 0.x for the web client, while the server reports the raw value. With a `min_client_version` above 0.x the web app would get a 426 with no build failure. `ARG VERSION=0.0.0-dev` is declared three times in deploy/docker/api.Dockerfile.

## Outcome
A VERSION that starts with `v` or has one or two dots fails the web build naming the value; the non-release forms (0.0.0-ci, dev) still pass.

## Code sections
src/web/scripts/version.mjs, src/web/tests/version.test.ts, deploy/docker/api.Dockerfile

## Acceptance checks
`VERSION=v1.2.3` fails the build; `0.0.0-ci`, `dev` and `1.2.3` pass.

## Needs
none

## Constraints
none
