-- Descriptive provenance belongs to a run, not its shared catalog.
ALTER TABLE runs ADD COLUMN source_branch TEXT;
