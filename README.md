# Prism

Prism is the operational state of information in the Prism family: the live data every other component reads, refines and hands on.

**input → prism (state) ← processors → formatted for the client**

Clients differ completely in what they need. A Telegram bot, a mini app, a signal relay and a trading assistant each ask for a different result, but all of them use the same family: one component admits information, others process it, one conducts the order, one formats the result. Prism holds the information while that happens.

## The family

| Repository | Role |
| --- | --- |
| `prism` | Operational state: the information being processed, and how it changes. |
| `prism-signal` | Gateway: normalizes what comes in from outside sources. |
| `prism-geo` | Position and map primitives: coordinates to a grid cell, cell to cell, distance on the globe. |
| `prism-hub` | Orchestrator: decides which component handles the information next. Owns nothing. |
| `prism-ai` | Processing with intelligence: refines information and records that it did. |
| `prism-mail` | Message processing and delivery. |
| `prism-porter` | Formatting: turns a result into what one client can show. |
| `prism-bot` | Templates and protocols for bot-style interfaces. |
| `prism-publish` | Publishing through third-party services. |

Clients such as `0xda-market/telegram-bot` or `0xda-market/trading-lab` are not part of the family. They bring their own information and receive a result in their own form; the family contains no client names, identifiers or concepts.

## Status

This repository holds the family's design and the record contract (`crates/prism-state`, see [`docs/state.md`](docs/state.md)); `prism-state` serves them to the hub on a Unix socket. The earlier publishing engine moved, with its history, to [`prism-publish`](https://github.com/aiaiaiai-org/prism-publish). The storage, the routing contract and how actions re-enter are not defined yet; see [`docs/ecosystem.md`](docs/ecosystem.md).

## Documentation

| Document | Purpose |
| --- | --- |
| [`records`](docs/state.md) | The record contract: versions, lifecycle, keys, offers |
| [`ecosystem`](docs/ecosystem.md) | Roles, dependency direction and forbidden coupling |
| [`engineering principles`](docs/engineering-principles.md) | SOLID, object boundaries, and dependency rules |
| [`copyright and licensing`](docs/licensing.md) | Apache-2.0 and aiaiaiai copyright policy |

Licensed under Apache-2.0.

<!-- © 2026 aiaiaiai · aiaiaiai.org -->
