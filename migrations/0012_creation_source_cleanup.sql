-- Legacy hashes are migration-only allocation inputs, never run source authority.
ALTER TABLE projects RENAME COLUMN accepted_commit TO allocation_seed_commit;
ALTER TABLE projects RENAME COLUMN acceptance_revision TO source_revision;
-- Reconcile all retained catalog IDs without numeric casts or integer limits.
UPDATE projects p SET allocation_counter = (
    SELECT value FROM (
        SELECT p.allocation_counter AS value
        UNION ALL SELECT cc.case_id FROM catalog_cases cc JOIN catalogs c ON c.id=cc.catalog_id WHERE c.project_id=p.id
    ) seeds ORDER BY length(value) DESC, value COLLATE "C" DESC LIMIT 1
);
-- Remote association already reconciled unmaterialized legacy IDs. A retained
-- accepted catalog is also sufficient to reconcile a local legacy seed.
UPDATE projects p SET allocation_seed_commit=NULL WHERE repository_url IS NOT NULL
    OR EXISTS(SELECT 1 FROM catalogs c WHERE c.project_id=p.id AND c.commit_id=p.allocation_seed_commit AND c.index_version=1);
