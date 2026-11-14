CREATE TABLE projects (
    id UUID PRIMARY KEY,
    repository_key TEXT NOT NULL UNIQUE,
    repository_path TEXT NOT NULL,
    published_branch TEXT NOT NULL,
    accepted_commit TEXT CHECK (accepted_commit ~ '^([0-9a-f]{40}|[0-9a-f]{64})$'),
    acceptance_revision BIGINT NOT NULL DEFAULT 0 CHECK (acceptance_revision >= 0)
);

CREATE TABLE document_versions (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    project_id UUID NOT NULL REFERENCES projects(id),
    content_hash BYTEA NOT NULL CHECK (octet_length(content_hash) = 32),
    source_bytes BYTEA NOT NULL,
    UNIQUE (project_id, content_hash),
    UNIQUE (project_id, id)
);

CREATE TABLE catalogs (
    id UUID PRIMARY KEY,
    project_id UUID NOT NULL REFERENCES projects(id),
    commit_id TEXT NOT NULL CHECK (commit_id ~ '^([0-9a-f]{40}|[0-9a-f]{64})$'),
    managed_directory TEXT NOT NULL,
    index_version INTEGER NOT NULL CHECK (index_version > 0),
    UNIQUE (project_id, commit_id, index_version),
    UNIQUE (project_id, id)
);

CREATE TABLE catalog_documents (
    project_id UUID NOT NULL,
    catalog_id UUID NOT NULL,
    path TEXT NOT NULL,
    document_version_id BIGINT NOT NULL,
    PRIMARY KEY (catalog_id, path),
    FOREIGN KEY (project_id, catalog_id) REFERENCES catalogs(project_id, id),
    FOREIGN KEY (project_id, document_version_id) REFERENCES document_versions(project_id, id)
);

CREATE TABLE catalog_cases (
    catalog_id UUID NOT NULL,
    case_id TEXT NOT NULL CHECK (case_id ~ '^[1-9][0-9]*$'),
    document_path TEXT NOT NULL,
    source_start BIGINT NOT NULL CHECK (source_start >= 0),
    source_end BIGINT NOT NULL CHECK (source_end > source_start),
    PRIMARY KEY (catalog_id, case_id),
    FOREIGN KEY (catalog_id, document_path) REFERENCES catalog_documents(catalog_id, path)
);

CREATE TABLE runs (
    id UUID PRIMARY KEY,
    project_id UUID NOT NULL REFERENCES projects(id),
    starting_catalog_id UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (project_id, starting_catalog_id) REFERENCES catalogs(project_id, id)
);
