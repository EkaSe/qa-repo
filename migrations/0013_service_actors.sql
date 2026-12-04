CREATE TABLE actors (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL,
    email TEXT NOT NULL,
    kind TEXT NOT NULL CHECK(kind IN ('human','automation','agent'))
);
CREATE TABLE access_tokens (
    id UUID PRIMARY KEY,
    project_id UUID NOT NULL REFERENCES projects(id),
    actor_id UUID NOT NULL REFERENCES actors(id),
    token_hash BYTEA NOT NULL UNIQUE CHECK(octet_length(token_hash)=32),
    created_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    revoked_at TIMESTAMPTZ
);
ALTER TABLE runs ADD COLUMN imported_by JSON;
