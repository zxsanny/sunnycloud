---
title: A strange number from a side check gets one or two quick looks, then it is recorded as inconclusive; never chase its cause for an hour
applies_when: a spike or benchmark leg gives a result that looks wrong (for example the iPhone Safari Argon2 timing, AZ-4005) and the cause is a setting or state of the device, not of our code
source: loop 1, 2026-12-15, AZ-4005 iPhone leg
---

Rule: when a measurement on the owner's device looks far off and the product itself works, record the number, name the
likely cause in one line, mark the leg inconclusive and move on. Allowed: one rerun and at most one short check that
tells apart "our code" from "the device". Not allowed: guessing settings one after another, rewriting test pages,
restarting the owner's phone or asking them to change phone settings, to explain a side number.

What happened: the iPhone ran the Argon2 timing 30 to 40 times slower than its chip should. Over about an hour and a
half I asked the owner to turn Lockdown Mode off (a phone restart), reran a 25-minute test twice, built a second
speed-check page and ran it on the phone and the Mac, and then asked them to check Low Power Mode, all for a leg that
does not block the product (the Mac and Android numbers already show the 64 MiB default is comfortable). The first
guess (Lockdown Mode) was wrong. The owner: "we never have to investigate THAT long and THAT much on such a minor
problem". Before spending the owner's time on a device, ask: does the answer change what we build? If not, stop.
