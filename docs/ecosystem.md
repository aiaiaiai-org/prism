# Ecosystem

Repository boundaries are ownership boundaries, not deployment choices.

Status: this document defines the target family architecture. Existing direct
client-to-Hub calls, Hub-owned transitional credentials, bot-mediated Telegram
delivery and Mail transports are implementation history, not evidence that the
target ingress, authorization and egress route has landed.

## Roles

| Component | Owns | Does not own |
| --- | --- | --- |
| `prism` | The operational state of information and its lineage | Processing, routing, formatting, transports |
| `prism-signal` | Ingress: normalize external observations and explicit authenticated client operation requests | Business rules, authorization decisions, routing, publishing |
| `prism-geo` | Position primitives: coordinates to a grid cell, cell to cell, distance on the globe; coordinates are not kept | What a cell means, who is in it, the resolution (the caller names it), maps, persistence |
| `prism-hub` | Sole operational orchestration: route selection, mediation, verification, delivery control, receipts | Domain information, product decisions, provider secrets at rest, external publication |
| `prism-ai` | Intelligent refinement of information, and the record that it was refined | Delivery, routing |
| `prism-mail` | Mail ingestion/processing and metadata refinement; existing delivery is transitional | Account authorization, orchestration, target outbound publication |
| `prism-porter` | Formatting a result for one client | Content decisions, transports |
| `prism-bot` | Templates and protocols for bot-style interfaces | Logic and content: it is interface only |
| `prism-publish` | Sole target outbound publishing transport: provider adapters and typed receipts | Account ownership, credential issuance, routing, scheduling, content decisions |
| `4x-ais` (external authority) | Personal identity, managed account grants and protected external-provider credential lifecycle | Prism routing, product decisions, content and provider publication execution |

## Shape

```mermaid
flowchart LR
    Client["Client interface"] --> Signal["Prism Signal: ingress"]
    Source["External source"] --> Signal
    Signal --> Hub["Prism Hub: orchestrator"]
    Hub <--> State["Prism: operational state"]
    Hub <--> AIS["4x-ais: identity + authorization + credential vault"]
    Hub <--> Product["External product: domain logic"]
    Hub <--> Process["Prism AI / Geo / Mail / other processors"]
    Hub <--> Porter["Prism Porter: presentation"]
    Hub --> Publish["Prism Publish: outbound execution"]
    Publish --> Provider["Third-party publication platform"]
    Publish --> Hub
    Hub -. result through registered interface .-> Client
```

This is a hub-and-spoke runtime contract, not a shared implementation or
deployment diagram. Components communicate with each other only via Hub:
Signal submits typed inputs; Hub reads/writes Prism state and calls the needed
processors, products and Porter; each returns its output to Hub. The next
component is selected by Hub, never directly called from a sibling. Processor
libraries can be reused locally without implying a peer service or transport.

Operational ingress distinguishes external observations (provenance, source
identity and time) from explicit client actions (authenticated actor and
operation intent). Signal admits and normalizes either; it does not grant
permissions, approve publication or infer user intent from a data event.
The interface's account-authorization screen may redirect to AIS/Meta and back
through the validated OAuth flow; this protocol traffic is not a bypass of
the Hub-owned operational route.

For an account connection/publication request, Hub verifies the actor and
asks AIS for the exact permission (person + managed profile + operation).
AIS is the proposed credential authority: Level 1 is the personal Identity,
Level 2 is a managed-profile account with explicit grants. Each provider
OAuth consent is separately recorded, with expiry, revocation and actual
scopes; no inherited Meta permission from a primary account. AIS issues a
bounded operation authorization and brokers a sealed credential envelope or
opaque redeemable capability for the selected target through Hub. Only Publish
may receive/unwrap the provider secret for the necessary outbound operation.
An internal scoped capability is not itself a Meta API access token; if the
provider token is broader-lived or broader-scoped, enforce the narrow operation
at the trusted execution boundary. The long-lived credential and refresh
lifecycle stay in AIS. Signal, state, processors, Porter, clients and logs
must not carry raw secrets.

Hub sends versioned content to processors and optionally Porter, which
replies with presentation; Hub validates the response and current grants,
creates or resolves the route, coordinates delivery and records the outcome.
For third-party publication Hub dispatches the explicit variant to Publish;
Publish calls the designated provider and returns a typed receipt, including
provider ID/link where available, or an explicit unknown outcome. Reconcile
uncertain external completion before any retry. Hub itself does not post,
send, or call provider publishing APIs in the target architecture. Ordinary
read-only UI state/results are returned through the registered client
interface, not posted to a provider.

The state records information and lineage without rewriting previous versions;
Hub governs movement and may keep operational control records (delivery
receipts/route/idempotency) as required during migration. It does not own
domain knowledge or duplicate the source-of-truth record.

### Migration boundary

- Implement new Threads publishing directly along this target route after
  AIS account binding and explicit channel authorization.
- Telegram currently has legacy bot-mediated delivery. Keep the existing
  behavior stable while a Telegram transport in Publish is implemented and
  validated; do not claim Publish currently ships a Telegram adapter.
- Existing direct client-to-Hub entry points, provider-feeds and other
  legacy transports remain compatibility boundaries until their individual
  replacements are verified. Mail processing is still separate from an
  outbound Publish adapter; do not silently redirect old transports.
- Preserve independent provider and product semantics, no second human
  identity, no real payment/trade logic in shared Prism, no activation by a
  documentation merge.

## Client boundary

`prism-hubot` is a first-class Prism client, intended to be the most
feature-complete reference bot. It is not a platform component, gateway for
other clients, or privileged owner of shared Prism capabilities. It is a peer
of `0x0sky/h-ua-bot` and future clients; these names are examples for readers,
not a closed registry or a dependency of the family.

Every client uses the same published, versioned family contracts and its own
identity, explicit capability grants, configuration and lifecycle. A richer
interface does not confer extra authority. Shared bot interface behavior belongs
in `prism-bot`; client-specific behavior belongs in the client repository.
Clients may consume shared interface libraries locally. Operational requests
enter through Signal and are mediated by Hub in the target; the existing Hub
API remains a compatibility surface until migration. No client calls another
client or shared service as an alternate operational path.

A client can be added, upgraded, replaced, paused or removed independently.
No shared Prism capability or another client's operation may require Hubot (or
any particular client) to be running. A client outage affects its own surface;
shared processing and other authorized clients remain independent.

## Rules

- Operational input enters through Signal; all Prism sibling calls are mediated by Hub, and external publication exits through Publish. Reusable interface libraries may be bundled locally.
- The family names no client in shared implementation or runtime contracts: no hard-coded product names, identifiers, channels or domain concepts in shared code, contracts or platform deployment. A client registers what it brings and what it wants; a tenth client never requires a change to the family.
- Information is never rewritten in place. Each step adds a new version that records what produced it.
- Processors are stateless and independent: any one runs, is tested and is replaced without the others.
- Hub is the orchestrator, not the owner of product state or business rules. Control-plane routing and delivery records are not domain information.
- Provider credential authority is AIS; secrets and credentials do not live in shared state, clients, or content processors. Hub brokers only operation-specific authorization and protected execution material.
- Products do not read each other's storage.

## Not defined yet

The record format is defined: see [`state.md`](state.md).


- how a client registers its inputs, routes and output form;
- the exact Signal client-action envelope, authorization proof and replay rules;
- how state is stored and retired;
- how the current Hub state and legacy transports migrate, including credential lifecycle, receipts and idempotency.

Each is decided in its own change, with the first client that needs it.

## Not in scope

`0x1` is a separate client with its own needs and protocols and is kept apart from this family for now.

<!-- © 2026 aiaiaiai · aiaiaiai.org -->
