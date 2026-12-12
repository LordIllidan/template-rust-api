-- Initial schema. Never edit an applied migration: add a new one (`just db-migration-add <name>`).
-- Keep the previous app version working (expand/contract: add nullable, backfill, then tighten).
CREATE TABLE example_items (
    id uuid PRIMARY KEY,
    name varchar(200) NOT NULL,
    status varchar(20) NOT NULL,
    created_at timestamptz NOT NULL,
    completed_at timestamptz NULL
);

CREATE INDEX ix_example_items_created_at ON example_items (created_at);

CREATE TABLE outbox_messages (
    id uuid PRIMARY KEY,
    type varchar(200) NOT NULL,
    payload jsonb NOT NULL,
    occurred_at timestamptz NOT NULL,
    processed_at timestamptz NULL,
    attempts integer NOT NULL DEFAULT 0,
    last_error varchar(2000) NULL
);

CREATE INDEX ix_outbox_messages_pending ON outbox_messages (occurred_at) WHERE processed_at IS NULL;
