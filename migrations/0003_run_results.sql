ALTER TABLE runs ADD COLUMN closed_at TIMESTAMPTZ;
-- The catalog key on a result is derived from its run, never caller supplied.
ALTER TABLE runs ADD CONSTRAINT runs_id_catalog_unique UNIQUE (id, starting_catalog_id);

CREATE TABLE run_results (
    run_id UUID NOT NULL,
    catalog_id UUID NOT NULL,
    case_id TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('passed', 'failed', 'skipped', 'blocked')),
    details JSON,
    revision BIGINT NOT NULL CHECK (revision > 0),
    PRIMARY KEY (run_id, case_id),
    FOREIGN KEY (run_id, catalog_id) REFERENCES runs(id, starting_catalog_id),
    FOREIGN KEY (catalog_id, case_id) REFERENCES catalog_cases(catalog_id, case_id)
);
