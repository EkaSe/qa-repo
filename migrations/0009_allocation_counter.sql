-- Decimal text preserves the parser's unbounded positive numeric ID namespace.
-- Zero means that no number has been issued by this counter yet.
ALTER TABLE projects ADD COLUMN allocation_counter TEXT NOT NULL DEFAULT '0'
    CHECK (allocation_counter ~ '^(0|[1-9][0-9]*)$');
