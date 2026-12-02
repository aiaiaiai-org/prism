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

<!-- © 2026 aiaiaiai · aiaiaiai.org -->
