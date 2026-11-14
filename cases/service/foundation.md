# Local service foundation

Use a dedicated PostgreSQL development database and follow the native setup in
`docs/development.md`. The service currently exposes health checks only; these
checks do not imply that shared runs or project registration are implemented.
The `.env.example` file documents settings, but qar does not load `.env` files.

## Configuration and health

- [ ] Starting without `DATABASE_URL` fails with an actionable error and exit code 2. <!-- test id=42 -->
  - [ ] Remove `DATABASE_URL` from this shell and run `cargo run -- serve`.
  - [ ] Confirm that no HTTP service remains running.
- [ ] Public bind addresses are rejected before database access. <!-- test id=43 -->
  - [ ] Set `QAR_LISTEN_ADDR` to `0.0.0.0:8080` and run `qar serve`.
  - [ ] Confirm the error requests a loopback address.
- [ ] A configured localhost service verifies migrations before serving requests. <!-- test id=44 -->
  - [ ] Set `DATABASE_URL` and restore `QAR_LISTEN_ADDR` to `127.0.0.1:8080`.
  - [ ] Start `cargo run -- serve` and request `/health/live` and `/health/ready`.
  - [ ] Confirm HTTP 200 with `alive` and `ready` statuses respectively.
- [ ] Restarting preserves the verified migration baseline. <!-- test id=45 -->
  - [ ] Stop the service with Ctrl+C and confirm that the port is released.
  - [ ] Restart against the same database and confirm readiness again.
- [ ] Connection failures do not expose credentials in command output. <!-- test id=46 -->
  - [ ] Use an unreachable local database URL containing a dummy password.
  - [ ] Confirm startup fails within the documented deadline without printing the password.

## Automated verification

`cargo test` checks configuration, redacted errors, and unavailable readiness
without PostgreSQL. To verify actual migrations, HTTP health, restart, checksum
rejection, and graceful shutdown, run the explicit PostgreSQL suite described in
`docs/development.md`. It creates and drops its own schema in the dedicated test
database; never point it at production.
