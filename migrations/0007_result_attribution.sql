-- Imported/local attribution remains self-declared, never authenticated actor IDs.
ALTER TABLE run_results ADD COLUMN attribution JSON;
