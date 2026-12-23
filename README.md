# Prism

Prism is the operational state of information in the Prism family: the live data every other component reads, refines and hands on.

**target information flow: Hub ingress → Signal → Hub → processing / state → Hub → Publish → destination**

Clients differ completely in what they need. A Telegram bot, a mini app, a signal relay and a trading assistant each ask for a different result, but all of them use the same family: Signal normalizes information, Hub accepts and orchestrates requests, processors and Porter transform it, and Publish executes outbound publication. Prism holds the information while that happens.

## The family

| Repository | Role |
| --- | --- |
| `prism` | Operational state: the information being processed, and how it changes. |
| `prism-signal` | Ingress normalization of external observations and authenticated client action intent. |
| `prism-geo` | Position and map primitives: coordinates to a grid cell, cell to cell, distance on the globe. |
| `prism-hub` | Authenticated ingress listener, service relay and sole intercomponent orchestrator; never directly publishes in the target. |
| `prism-ai` | Processing with intelligence: refines information and records that it did. |
| `prism-mail` | Mail-specific source adapters and processing; existing outbound delivery is transitional. |
| `prism-porter` | Formatting: turns a result into what one client can show. |
| `prism-bot` | Templates and protocols for bot-style interfaces. |
| `prism-publish` | Sole target outbound provider publication/channel-reply transport and receipt producer. |

Clients such as `0xda-market/telegram-bot` or `0xda-market/trading-lab` are not part of the family. They bring their own information and receive a result in their own form; the family contains no client names, identifiers or concepts.

## Target boundaries

All Prism siblings communicate through Hub, never each other. Hub authenticates
incoming client actions and external observations and invokes Signal for
normalization. Family `hub.v1` relays and signed AIS security events enter Hub
directly. Mail retains its source adapters and returns artifacts to Hub.

AIS owns provider credentials and pushes signed grants; Hub checks the verified
local grant at reservation and obtains an access token from AIS only for the
authorized operation. Hub and Publish handle that token in transient trusted
memory, never persist or log it; AIS retains the durable credentials and
refresh lifecycle. Porter returns presentation to Hub. Only Publish calls the
provider to publish or deliver a channel reply (including bot commands); it
returns typed receipts to Hub. Synchronous interface responses and protocol
acknowledgements are not external publication.

Threads is the first intended new implementation. Current Telegram bot delivery,
unnormalized client actions, legacy outbound transports and Hub-held durable
credentials remain transitional until each migration is validated. See the
[target ecosystem contract](docs/ecosystem.md).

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
