-- Reset retains a row so result revisions never restart after clearing a status.
ALTER TABLE run_results DROP CONSTRAINT run_results_status_check;
ALTER TABLE run_results ADD CONSTRAINT run_results_status_check
    CHECK (status IN ('passed', 'failed', 'skipped', 'blocked', 'not_run'));
