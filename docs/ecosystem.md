# Ecosystem

Repository boundaries are ownership boundaries, not deployment choices.

## Roles

| Component | Owns | Does not own |
| --- | --- | --- |
| `prism` | The operational state of information and its lineage | Processing, routing, formatting, transports |
| `prism-signal` | Admitting outside evidence as normalized information | What is done with it afterwards |
| `prism-geo` | Position primitives: coordinates to a grid cell, cell to cell, distance on the globe; coordinates are not kept | What a cell means, who is in it, the resolution (the caller names it), maps, persistence |
| `prism-hub` | The route: which component handles the information next | Any information; it keeps no state of its own |
| `prism-ai` | Intelligent refinement of information, and the record that it was refined | Delivery, routing |
| `prism-mail` | Processing and delivery of messages | Accounts, the route, formatting for a client |
| `prism-porter` | Formatting a result for one client | Content decisions, transports |
| `prism-bot` | Templates and protocols for bot-style interfaces | Logic and content: it is interface only |
| `prism-publish` | Publishing through third-party services | Accounts and scheduling decisions |

## Shape

```text
input ──► prism-signal ──► prism (state)
                              ▲  │
              processors ─────┘  │  read by
        (prism-ai, others)       ▼
                      prism-hub chooses each next step
                              │
                         prism-porter ──► client
```

A processor reads information, returns a new version of it and forgets it. The hub decides from the information's lineage what has already been done to it, for example that it has passed through `prism-ai`, and sends it on. The last step of a route is the porter, which gives the client the form it asked for.

## Client boundary

`prism-hubot` is a first-class Prism client, intended to be the most
feature-complete reference bot. It is not a platform component, gateway for
other clients, or privileged owner of shared Prism capabilities. It is a peer
of `0x0sky/h-ua-bot` and future clients; these names are examples for readers,
not a closed registry or a dependency of the family.

Every client uses the same published, versioned Hub contracts and its own
identity, explicit capability grants, configuration and lifecycle. A richer
interface does not confer extra authority. Shared bot interface behavior belongs
in `prism-bot`; client-specific behavior belongs in the client repository.
Clients may consume shared interface libraries locally, but their access to
shared platform services is through Hub, not another client.

A client can be added, upgraded, replaced, paused or removed independently.
No shared Prism capability or another client's operation may require Hubot (or
any particular client) to be running. A client outage affects its own surface;
shared processing and other authorized clients remain independent.

## Rules

- Clients access shared platform services only through the hub; reusable interface libraries may be bundled locally.
- The family names no client in shared implementation or runtime contracts: no hard-coded product names, identifiers, channels or domain concepts in shared code, contracts or platform deployment. A client registers what it brings and what it wants; a tenth client never requires a change to the family.
- Information is never rewritten in place. Each step adds a new version that records what produced it.
- Processors are stateless and independent: any one runs, is tested and is replaced without the others.
- The hub holds no information and no business rule.
- Secrets and credentials do not live in the shared state.
- Products do not read each other's storage.

## Not defined yet

The record format is defined: see [`state.md`](state.md).


- how a client registers its inputs, routes and output form;
- how an action taken in a client (a button, a reply) re-enters as new information;
- how state is stored and retired;
- how `prism-hub` moves the state it owns today.

Each is decided in its own change, with the first client that needs it.

## Not in scope

`0x1` is a separate client with its own needs and protocols and is kept apart from this family for now.

<!-- © 2026 aiaiaiai · aiaiaiai.org -->
