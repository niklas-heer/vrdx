+++
schema_version = 1
id = "01JTW3A7K04PBM8V9N2R6Q5ZWC"
title = "Emit legacy CSV payout exports"
date = "2025-05-10"
status = "deprecated"
tags = ["orders", "payments"]
depends_on = ["01JY1NHEY08PZC4TQN6HWJ2RKY"]
+++

## Decision

Generate nightly CSV payout files from the Postgres order tables for finance reconciliation.

## Why

Accounting imported spreadsheets each morning before our payment provider offered webhook settlement reports. Generating files from Postgres kept totals aligned with captured orders.

## Consequences

- Finance now reconciles from provider settlement webhooks instead of nightly exports.
- The export script stays retired in history so nobody assumes it still runs.
