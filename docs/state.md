# Records

A record is one piece of information the family is processing. The contract is the `prism-state` crate; this page says what it means.

## Shape

```json
{
  "kind": "example.position",
  "subject": "trader-1/position-7",
  "versions": [
    {
      "number": 1,
      "event": "issued",
      "at": "2026-12-02T08:00:00Z",
      "by": "client-a",
      "body": {"side": "long"},
      "keys": ["instrument-x", "trader-1"],
      "offers": [{"id": "follow", "until": "2026-12-02T08:15:00Z"}]
    },
    {
      "number": 2,
      "event": "acted",
      "at": "2026-12-02T08:01:00Z",
      "by": "prism-hub",
      "body": {"side": "long"},
      "keys": ["instrument-x", "trader-1"],
      "offers": [{"id": "follow", "until": "2026-12-02T08:15:00Z"}],
      "action": {"offer": "follow", "actor": "owner-a"}
    }
  ]
}
```

- **kind** says what the record is, in two or more dot-separated lowercase words. A client chooses its kinds; the family attaches no meaning to them.
- **subject** says what it is about, unique within its kind.
- **body** is a JSON object of at most 64 KiB. Only the component that understands the kind reads it.
- **keys** are what a subscription matches: a grid cell, a trader code, anything. A set (sorted, each once), at most 64. They are compared, never interpreted.
- **offers** are the actions a person may take now, at most 8, each named once, each open until `until` or until the record ends.
- **by** names the component that produced the version. It is how the hub tells what has already been done to a record.

## Lifecycle

| Event | Meaning |
| --- | --- |
| `issued` | The record came into being. Only the first version. |
| `superseded` | The body, keys or offers changed. A version that changes nothing is refused. |
| `acted` | A person took an open offer. It carries `action` and changes nothing else; one actor takes one offer once. |
| `resolved` | The subject ended the ordinary way. |
| `expired` | Its time passed without an ending. |
| `retracted` | It was wrong and is withdrawn. |

The last three are final: they close every offer, and nothing happens to the record afterwards.

## Rules

- A record is never rewritten. Each version is numbered from 1 without gaps; time is UTC and never goes backwards.
- Content not given in a change carries over from the previous version.
- A stored record is checked again by every rule when it is read back.
- The crate is pure: no clock, storage or network. Callers pass the time.

## Storage

`prism-state-store` keeps records in PostgreSQL under the `prism_state` schema. A write goes through the contract first and is refused unless the record is still at the version the writer saw. A read rebuilds the record and checks it again. Only open records are matched by key, and every stored version also enters one global order (`changes`) for whoever follows the state.

## Service

`prism-state` serves records over HTTP on a Unix socket, for the hub only. It opens no network port: the socket lives in a volume shared with the hub, and the database is reached through its own socket with a role that needs no password. No token or password exists for it.

| Route | Does |
| --- | --- |
| `POST /v1/records` | Issue a record: `kind`, `subject`, `by`, `body`, `keys`, `offers`. Issuing the same one again returns it with 200. |
| `GET /v1/records/{id}` | The record, every version and its current standing. |
| `GET /v1/records?kind=&subject=` | The same, found by kind and subject. |
| `GET /v1/records/{id}/versions/{number}` | Read one immutable version by record id and version number, with kind, subject and `issued_by`, the origin the first version was written with (whatever the writer stated, not a signature). Only that version is read. Unknown records and versions are 404. |
| `POST /v1/records/{id}/versions` | Append: `expected` (the version the caller saw), `event`, `by`, and the content that changes or the `action`. |
| `POST /v1/match` | Open records whose current keys include any of `keys`. |
| `GET /v1/changes?after=&limit=` | Every stored version after `after`, in order. |
| `GET /healthz` | Liveness. |

The service stamps every version with its own clock; a time from a source belongs in the body. Errors name themselves: `not_found`, `stale_version`, `subject_taken`, `offer_closed`, `already_acted`, `record_ended`, `invalid_version`, `store_unavailable`.

Configuration: `PRISM_STATE_SOCKET` (the socket path) and the standard `PGHOST` (normally the database's socket directory), `PGPORT`, `PGUSER` and `PGDATABASE`. The role needs no password; none of these is a secret.

## Hub

The hub is the only client of the service and the only way in for everyone else. A client authenticates to the hub, never to this service. With `records:write` it can:

| Hub route | Does |
| --- | --- |
| `POST /api/v1/records` | Issue a record. The hub stamps who brought it (`client-<principal>`); the client cannot name another source. |
| `POST /api/v1/records/revise` | Supersede, resolve, expire or retract one of the client's own records. Another client's record is reported as not found. |
| `POST /api/v1/records/act` | The issuing client reports that a person took an offer. The hub adds the `acted` version itself, from `prism-hub`. |

The hub reaches the service through `PRISM_STATE_SOCKET`. Without it the routes do not exist, and with it but without a running service they answer 503. Offers also travel in a delivery (`offers` on `private-delivery`), so the client's own interface can draw them; the hub never reads what a reference means.

## Deployment

`aiaiaiai-org/infra` defines two workloads on `edge-dev-1`: `prism-state-postgres`, whose TCP stays inside its container, and `prism-state`. Two socket volumes carry all contact, and nothing else is shared:

- `prism-state-db-socket` joins the database and the service: the database's socket, reached by a role that needs no password;
- `prism-state-socket` joins the service and `prism-hub`: the service's own socket, which is how the hub is told apart from everything else on the network.

The image is `ghcr.io/aiaiaiai-org/prism:<commit>`, published and attested by `Publish image` after Full CI on `master`. Neither workload has a secret. Each deploy is a separate, explicitly authorized step; until it is made the contracts are only definitions.

<!-- © 2026 aiaiaiai · aiaiaiai.org -->
