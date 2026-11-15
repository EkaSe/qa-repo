-- Import may verify current documents against a later commit while retaining
-- the original source hash as provenance. It never advances project acceptance.
ALTER TABLE runs ADD COLUMN origin_commit_id TEXT
    CHECK (origin_commit_id ~ '^([0-9a-f]{40}|[0-9a-f]{64})$');
