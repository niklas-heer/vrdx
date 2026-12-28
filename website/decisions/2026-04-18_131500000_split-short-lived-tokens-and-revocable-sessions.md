+++
schema_version = 1
id = "01KP8N2M407VWC6RBY9FJ3K8XD"
title = "Split short-lived tokens and revocable sessions"
date = "2026-04-18"
status = "accepted"
tags = ["sessions", "security"]
supersedes = ["01K9W4B8T0Q7ZH4NDM8XK2TR6V"]
depends_on = ["01JY1NHEY08PZC4TQN6HWJ2RKY"]
+++

## Decision

Issue 15-minute signed cookies paired with a rotating refresh record in Postgres so a compromised session ends within 15 minutes of being revoked.

## Why

Enterprise customers needed quick sign-out on lost laptops. Maintaining an in-memory denylist across regions grew brittle, while Postgres already stores account state and handles the low refresh volume cleanly.

## Consequences

- Ordinary requests still verify locally without hitting the database.
- Revoking a session blocks refresh immediately and bounds exposure to 15 minutes.
- Refresh traffic relies on Postgres availability, shared with order writes.
