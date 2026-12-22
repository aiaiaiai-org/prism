# Prism

Prism is the operational state of information in the Prism family: the live data every other component reads, refines and hands on.

**target: input → Signal → Hub → processing / state → Hub → Publish → destination**

Clients differ completely in what they need. A Telegram bot, a mini app, a signal relay and a trading assistant each ask for a different result, but all of them use the same family: Signal admits information, Hub conducts the order, processors and Porter transform it, and Publish executes outbound publication. Prism holds the information while that happens.

## The family

| Repository | Role |
| --- | --- |
| `prism` | Operational state: the information being processed, and how it changes. |
| `prism-signal` | Sole operational ingress: normalizes external observations and authenticated client requests. |
| `prism-geo` | Position and map primitives: coordinates to a grid cell, cell to cell, distance on the globe. |
| `prism-hub` | Sole intercomponent orchestrator: directs each step and records control-plane outcomes; never directly publishes in the target. |
| `prism-ai` | Processing with intelligence: refines information and records that it did. |
| `prism-mail` | Mail intake and processing; existing direct delivery is transitional. |
| `prism-porter` | Formatting: turns a result into what one client can show. |
| `prism-bot` | Templates and protocols for bot-style interfaces. |
| `prism-publish` | Sole target external publication transport and receipt producer. |

Clients such as `0xda-market/telegram-bot` or `0xda-market/trading-lab` are not part of the family. They bring their own information and receive a result in their own form; the family contains no client names, identifiers or concepts.

## Target boundaries

All Prism siblings communicate through Hub, never each other. Client actions
and external observations enter through Signal; Hub mediates state access,
product analysis, AI/geo/mail processing and Porter presentation. Hub checks
identity, managed-account grants and protected provider credentials with
external identity authority `4x-ais`; only Publish receives the bounded
execution material and calls the selected publishing provider, returning a
receipt to Hub. Read-only client results are not external publications.

Threads uses this route for new implementation. Current Telegram bot delivery,
direct Hub APIs, legacy transports and credential storage remain transitional
until each migration is validated. See the [target ecosystem contract](docs/ecosystem.md).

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
