# Framework_Axum

A Rust (Axum + sqlx + Postgres) API framework: one folder per API, one query per API by default.

**Status:** early. The workspace tests pass locally. Payment providers, push, SMS and WhatsApp have only
been run against local stubs, the Dockerfile has never been built, and `compat/node` has not been tried
with the client it targets.

## Run it

Needs Rust 1.89+ and Postgres. Copy `.env.example` to `.env`, fill it in, then `MIGRATE=1 cargo run`.
Building without a database works with `SQLX_OFFLINE=true`.

## Use it in a project

```toml
[dependencies]
fw-server = { git = "https://github.com/BSSE23029/Framework_Axum" }
fw-core = { git = "https://github.com/BSSE23029/Framework_Axum" }
```

`tools/git-sync.sh` (`--dry-run` to preview) moves the project to the latest framework commit and builds it.

## Layout

| Folder | Holds |
|---|---|
| `framework/` | `core`, `macros`, `crypto`: what every API depends on |
| `features/` | One crate per capability (otp, payments, console, i18n, ...) |
| `compat/node/` | Lets the Node-era Flutter client talk to this backend |
| `tools/` | Command-line programs: `crud`, `converter`, `backup` |
| `app/` | The server, plus the reference APIs |
| `tools/testkit/` | Integration tests on scratch databases (`fwtest_*`) |
| `migrations/` | `main/` and `security/` |

## Inside a crate

```
src/
  lib.rs                      routes() and public items only
  apis/<resource>/mod.rs      shared types for the resource, and its routes()
  apis/<resource>/<op>/       one API: mod.rs (handler) and query.sql
  <module>/                   library code, with the queries only it uses
  sql/                        queries shared across the crate
```

Copy `app/src/apis/items/` to start a new resource.

## `api!` keys

| Key | Meaning |
|---|---|
| `name`, `route`, `input`, `output` | Always required |
| `auth: public \| session`, `permission: "a"` or `["a", "b"]` | Who may call; a list needs all of them |
| `sql`, `params`, `fetch: one \| optional \| all` | The default: one checked query, `ctx.tenant_id` bound |
| `transaction: handler` | Instead of the three above, when one query is not enough |
| `before`, `after` | Hooks inside the transaction; `after` may change the output, an error rolls back |
| `message: "code"` | The `messages` text for the caller's language, added to a success reply |
| `committed` | Runs after commit (mail, HTTP); a failure only adds a warning |
| `audit: "action"` | One `admin_audit` row in the same transaction |
| `files: true` | Takes multipart file parts (`ctx.files`); text fields fill the input. Implies `encryption: false` |
| `platforms`, `version: 2.0`, `step: 2`, `otp: true`, `encryption: false`, `max_body` | Per-API switches |
| `cross_tenant: true` | No tenant filter; needs a permission |

Hook signatures: `before(&App, &Ctx, &mut Db, &mut Input)`, `after(&App, &Ctx, &mut Db, &mut Output)`,
`committed(&App, &Ctx, &Output)`, transaction `handler(&App, &Ctx, &mut Db, Input) -> Result<Output>`.

The macro cannot check the queries of a `transaction:` handler for the tenant filter: give each one a test with
two tenants and a non-admin user (`tools/testkit`).

## Query cache

`.sqlx/` lets the workspace build without a database (`SQLX_OFFLINE=true`). After changing a query or a
migration, regenerate it against a migrated database with `cargo sqlx prepare --workspace -- --all-targets`,
or without that tool:

```sh
cargo clean && rm -rf .sqlx && mkdir .sqlx && SQLX_OFFLINE_DIR=$PWD/.sqlx cargo check --workspace --all-targets
```

## API collection

`postman/run.sh` runs `postman/collection.json` with newman against a server on a fresh pair of databases
(`postman/seed.sql`), with mail going to a local catcher. A new API gets its requests there.
