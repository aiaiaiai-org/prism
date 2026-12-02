-- © 2026 aiaiaiai · aiaiaiai.org
-- SPDX-License-Identifier: Apache-2.0
-- One row per record with its current standing; versions are append-only and carry the whole
-- version as the contract defines it, so a read rebuilds and re-checks the record.
CREATE TABLE prism_state.records (
  id bigserial PRIMARY KEY,
  kind text NOT NULL,
  subject text NOT NULL,
  version integer NOT NULL CHECK (version >= 1),
  status text NOT NULL CHECK (status IN ('open', 'resolved', 'expired', 'retracted')),
  UNIQUE (kind, subject)
);

CREATE TABLE prism_state.versions (
  record_id bigint NOT NULL REFERENCES prism_state.records (id),
  number integer NOT NULL CHECK (number >= 1),
  event text NOT NULL,
  at timestamptz NOT NULL,
  doc jsonb NOT NULL,
  -- A global order of every change, for whoever follows the state.
  seq bigserial NOT NULL UNIQUE,
  PRIMARY KEY (record_id, number)
);

-- The keys of open records only, so a match never returns something that has ended.
CREATE TABLE prism_state.open_keys (
  key text NOT NULL,
  record_id bigint NOT NULL REFERENCES prism_state.records (id),
  PRIMARY KEY (key, record_id)
);
