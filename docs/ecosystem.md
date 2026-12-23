# Ecosystem

Repository boundaries are ownership boundaries, not deployment choices.

Status: this document defines the target Prism information and publication
architecture. Existing unnormalized client actions, Hub-owned transitional
credentials, bot-mediated Telegram delivery and Mail outbound transports are
not evidence that the target route has landed. The family service relay and
signed AIS security events remain direct Hub interfaces by design.

## Roles

| Component | Owns | Does not own |
| --- | --- | --- |
| `prism` | The operational state of information and its lineage | Processing, routing, formatting, transports |
| `prism-signal` | Ingress normalization: external observations and authenticated client action intent | Business rules, authorization decisions, routing, publishing |
| `prism-geo` | Position primitives: coordinates to a grid cell, cell to cell, distance on the globe; coordinates are not kept | What a cell means, who is in it, the resolution (the caller names it), maps, persistence |
| `prism-hub` | Authenticated ingress listener, sole orchestration and service relay: route selection, mediation, verification, delivery control, receipts | Domain information, product decisions, provider secrets at rest, external publication |
| `prism-ai` | Intelligent refinement of information, and the record that it was refined | Delivery, routing |
| `prism-mail` | Mail-specific source adapters, processing and metadata refinement; existing outbound delivery is transitional | Account authorization, orchestration, target outbound publication |
| `prism-porter` | Formatting a result for one client | Content decisions, transports |
| `prism-bot` | Templates and protocols for bot-style interfaces | Logic and content: it is interface only |
| `prism-publish` | Sole target outbound provider transport: publication, channel replies and typed receipts | Account ownership, credential issuance, routing, scheduling, content decisions |
| `4x-ais` (external authority) | Personal identity, managed account grants and protected external-provider credential lifecycle | Prism routing, product decisions, content and provider publication execution |

## Shape

```mermaid
flowchart LR
    Client["Client interface"] -->|action / observation| Listener["Hub: authenticated ingress"]
    Source["External source"] --> Listener
    Listener --> Signal["Prism Signal: normalization"]
    Signal --> Hub["Prism Hub: orchestrator"]
    Service["Family service"] <-->|hub.v1 relay| Hub
    MailSource["Mail source"] --> Mail["Prism Mail: source adapters"]
    Hub <-->|read / artifact| Mail
    Hub -->|mail artifact normalization| Signal
    Hub <--> State["Prism: operational state"]
    AIS["4x-ais: identity + authorization + credential vault"] -->|signed grant events| Hub
    Hub <-->|authenticated credential handoff| AIS
    Hub <--> Product["External product: domain logic"]
    Hub <--> Process["Prism AI / Geo / other processors"]
    Hub <--> Porter["Prism Porter: presentation"]
    Hub --> Publish["Prism Publish: outbound execution"]
    Publish --> Provider["Third-party publication platform"]
    Publish --> Hub
    Hub -. synchronous response .-> Client
```

This is a hub-and-spoke runtime contract, not a shared implementation or
deployment diagram. Components communicate with each other only via Hub:
Hub invokes Signal for typed inputs, reads/writes Prism state and calls the
needed processors, products and Porter; each returns its output to Hub. The next
component is selected by Hub, never directly called from a sibling. Processor
libraries can be reused locally without implying a peer service or transport.

### Ingress and relay boundaries

The Hub-owned ingress listener accepts external observations (provenance,
source identity and time) and explicit client actions (actor and operation
intent). Hub authenticates the caller and verifies applicable identity or
source proof before invoking Signal, then authorizes the normalized action
before orchestration. A channel adapter may verify provider-specific transport
proof; Hub verifies the resulting authenticated context. Signal is the single
normalization boundary for these inputs, not a network gateway or identity
authority. It may run as a stateless library or Hub-invoked process and never
grants permissions, approves publication or infers user intent from evidence.

Authenticated family service requests, responses and events under
[`hub.v1`](https://github.com/aiaiaiai-org/prism-hub/blob/master/docs/hub-protocol.md)
go directly to Hub, including AIS security events. These are control/relay
traffic, not new Prism observations or client action envelopes. When a service
submits an observation or action for Prism processing, Hub invokes Signal for
that input irrespective of its transport. Signal is not in the service relay.

Mail retains its provider-specific read-only source adapters and mail-domain
processing. Hub invokes Mail, receives its artifact and invokes Signal when
admitting the resulting observation into the shared Prism information flow;
Mail does not call Signal or another sibling directly. Mail-specific parsing
is not a second shared ingress boundary. No outbound Mail provider mutation
is authorized by an incoming artifact.

The interface's account-authorization screen may redirect to AIS/Meta and back
through the validated OAuth flow; sign-in and token exchange remain the
`hub.v1` front-door exceptions. This protocol traffic is not a bypass of the
Hub-owned operational route.

### Authorization and credential handoff

AIS is the target credential and grant authority: Level 1 is the personal
Identity, Level 2 is a managed-profile account with explicit grants. Each
provider OAuth consent is separately recorded, with expiry, revocation and
actual scopes; no inherited Meta permission from a primary account.

AIS pushes audience-bound signed permission events to Hub
(`POST /api/v1/ais/events`); Hub verifies the signature and retains the
highest revision for the corresponding product/profile grant. Hub uses its
local verified grant state, rechecking the actor/owner, profile, operation,
expiry and rule in the transaction that reserves the right to publish. Missing,
revoked or invalid grants fail closed; stale/replayed events cannot restore
permission. This preserves the existing
[Hub permission contract](https://github.com/aiaiaiai-org/prism-hub/blob/master/docs/trading-outcome-publication.md);
there is no separate synchronous grant-polling protocol.

For each reserved provider operation, Hub requests execution credentials from
AIS over authenticated TLS, bound to that operation, product, person, managed
profile and provider/app/account. AIS checks its authoritative current grant
and consent at issuance, refusing invalid, revoked or insufficiently scoped
requests. Hub must recheck the local grant after issuance and immediately before
dispatch; if issuance fails or a newer revocation has invalidated the grant,
abort without calling the provider and record a definite non-publication.
This is a credential handoff, not a replacement for signed push. Neither a
local grant check nor issuance guarantees cancellation of a provider request
already in flight.

AIS returns a provider access token to Hub only for this operation. Prefer a
provider-supported short-lived access token; do not claim a longer-lived
provider token is single-use or scope-limited by our internal contract.
The refresh token, durable provider credentials and renewal lifecycle remain
in AIS. Hub necessarily sees the access token in bounded process memory and
passes it to Publish using a private per-operation input (stdin through a
dedicated child-process pipe when co-located). Only Hub and Publish are in
this transient credential trust boundary; Publish never calls AIS. A shared
host is trusted, not a cryptographic isolation boundary. No recipient encryption
key or redeemable capability is assumed. If a remote deployment is later
required, its authenticated confidential handoff must be specified separately.

Hub and Publish must enforce the selected operation and destination even if
the provider token has wider scope, and release secret references promptly.
Never put raw tokens in arguments, environment, content variants, ordinary
protocol payloads, durable queues, shared state, logs, traces, receipts, crash
dumps or public responses. Signal, other processors, Porter and clients never
receive raw provider tokens. The concrete credential input and resolver
contract remain to be implemented; the existing opaque `CredentialRef` is not
proof of this handoff.

### Presentation, publication and replies

Hub sends versioned content to processors and optionally Porter, which
returns presentation to Hub, never directly to a channel. Hub validates the
response and current grants, resolves the route, coordinates delivery and
records the outcome. For third-party delivery Hub dispatches an explicit
variant to Publish; Publish calls the designated provider and returns a typed
receipt, including provider ID/link where available, or an explicit unknown
outcome. Reconcile uncertain external completion before any retry.

Hub itself does not post, send, or call provider publishing APIs in the target.
This includes bot interaction replies such as `/help`: if a response requires
a Telegram or other channel API, Hub routes it to Publish with its own
interaction/service authorization, destination and provider credential policy;
it is not automatically authorized as a managed-profile public post. A
synchronous response on the requesting interface (e.g. a Mini App HTTP
response) is returned by Hub through that interface and is not provider
publication. Protocol acknowledgements are likewise not publication.

The older `hub.v1` description of Porter handing a message to a channel is
transitional for implementation; the target replaces only that delivery step
with Hub → Publish, preserving source-owned outboxes, transient relay,
idempotency and channel acceptance before delivery acknowledgement.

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
- Existing client actions and observations that bypass Signal normalization,
  legacy provider feeds and outbound transports remain compatibility
  boundaries until their individual replacements are verified. Direct
  `hub.v1` relays, AIS security events and Mail read adapters are target
  boundaries, not migration defects. Do not silently redirect old transports.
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
Clients may consume shared interface libraries locally. New Prism actions and
observations enter the Hub-owned listener and pass through Signal for
normalization; authenticated family service relays go directly to Hub.
Existing action APIs that bypass normalization remain compatible until
migration. No client calls another client or shared service as an alternate
operational path.

A client can be added, upgraded, replaced, paused or removed independently.
No shared Prism capability or another client's operation may require Hubot (or
any particular client) to be running. A client outage affects its own surface;
shared processing and other authorized clients remain independent.

## Rules

- External observations and client actions are normalized by Signal at Hub ingress; `hub.v1` relays and AIS security events enter Hub directly. All Prism sibling calls are mediated by Hub; provider publication and channel replies exit through Publish. Reusable interface libraries may be bundled locally.
- The family names no client in shared implementation or runtime contracts: no hard-coded product names, identifiers, channels or domain concepts in shared code, contracts or platform deployment. A client registers what it brings and what it wants; a tenth client never requires a change to the family.
- Information is never rewritten in place. Each step adds a new version that records what produced it.
- Processors are stateless and independent: any one runs, is tested and is replaced without the others.
- Hub is the orchestrator, not the owner of product state or business rules. Control-plane routing and delivery records are not domain information.
- Provider credential authority is AIS. Hub and Publish may handle access tokens only in transient trusted memory for a selected authorized operation; durable credentials and renewal stay in AIS. No secret enters shared state, clients, other content processors or diagnostics.
- Products do not read each other's storage.

## Not defined yet

The record format is defined: see [`state.md`](state.md).

- how a client registers its inputs, routes and output form;
- the exact Hub listener routes, provider-proof adapters, Signal client-action envelope, authorization proof and replay rules;
- the AIS credential issuance and private Hub-to-Publish input/resolver contracts, including expiry, revocation, failure and isolation tests;
- how state is stored and retired;
- how the current Hub state and legacy transports migrate, including credential lifecycle, receipts and idempotency; align the related Hub, Signal, Mail, Porter, Publish and AIS contracts before activating any new path.

Each is decided in its own change, with the first client that needs it.

## Not in scope

`0x1` is a separate client with its own needs and protocols and is kept apart from this family for now.

<!-- © 2026 aiaiaiai · aiaiaiai.org -->
