-- URL identity is exact; local identity remains available only for legacy migration.
ALTER TABLE projects ALTER COLUMN repository_key DROP NOT NULL;
ALTER TABLE projects ALTER COLUMN repository_path DROP NOT NULL;
ALTER TABLE projects ADD COLUMN repository_url TEXT COLLATE "C";
CREATE UNIQUE INDEX projects_repository_url_unique ON projects(repository_url);
ALTER TABLE projects ADD CONSTRAINT projects_source_present CHECK (
    (repository_key IS NULL) = (repository_path IS NULL)
    AND (repository_url IS NOT NULL OR repository_path IS NOT NULL)
);
