# GitLab Java Indexer

GitLab Java Indexer builds a searchable index of Java types declared in GitLab projects. It discovers projects and tags available to the configured GitLab account, indexes declarations such as classes, records, interfaces and enums, and associates each fully qualified class name (FQCN) with its source file and Git reference. Its HTTP API retrieves the file containing a type when given its FQCN and a reference, such as a tag.

The index is stored locally with [Tantivy](https://github.com/quickwit-oss/tantivy). The Java parser recognises classes, records, interfaces, annotations and enums, including nested types. For example, `com.example.Outer$Inner` refers to a nested type.

## Features

- Asynchronous access to the GitLab API, including rate-limit retries and graceful cancellation.
- Initial discovery of non-archived projects the configured account belongs to, followed by tag reconciliation.
- Incremental indexing tasks submitted through a GitLab tag-event webhook.
- Local, persistent Tantivy index mapping Java type names to source files and Git references.
- HTTP endpoints for searching indexed source and receiving GitLab tag events.

## Requirements

- Rust stable 1.85 or later.
- A GitLab personal or project access token with permission to read the projects and repository contents you want to index. The `read_api` and `read_repository` scopes are typically required.

The configured account only discovers projects of which it is a member. Make sure it can access the repositories to be indexed.

## Configuration

Configuration can be supplied through `config.toml`, `config.local.toml`, and environment variables. Later sources override earlier ones:

1. `config.toml`, if present.
2. `config.local.toml`, if present (loaded in debug builds only).
3. Environment variables beginning with `APP__`.

The application also loads a `.env` file from the working directory. Keep credentials out of committed configuration files; `.env`, `config.toml` and `config.local.toml` are ignored by Git in this repository.

For example, configure the GitLab connection with environment variables:

```sh
export APP__GITLAB__HOST=gitlab.com
export APP__GITLAB__TOKEN=your_gitlab_access_token
```

Or create a local `.env` file:

```dotenv
APP__GITLAB__HOST=gitlab.com
APP__GITLAB__TOKEN=your_gitlab_access_token
```

The optional TOML settings and their defaults are:

```toml
[gitlab]
host = "gitlab.com"
token = "CHANGE_ME"

[http]
host = "127.0.0.1"
port = 3000

[index]
data_path = "./data/"
writer_memory_budget_in_bytes = 15000000

[tokio_runtime]
# Defaults to the available CPU parallelism.
worker_threads = 4
max_blocking_threads = 512
```

Replace the GitLab token placeholder before starting the application. The HTTP server binds to `127.0.0.1:3000` by default. Change `APP__HTTP__HOST` and `APP__HTTP__PORT` to use a different address or port. The index directory must exist and be accessible to the application.

## Run

From the repository root, with the GitLab settings configured:

```sh
cargo run --release
```

The service starts the HTTP API, discovers accessible projects and tags, and queues work to index Java type declarations and associate them with their source files. Indexed documents are committed as indexing proceeds and remain in the configured data directory between runs. Press `Ctrl+C` to shut down gracefully.

To see more detailed logs, set `RUST_LOG`, for example:

```sh
RUST_LOG=debug cargo run
```

## REST API

The default base URL is `http://127.0.0.1:3000`. Requests use JSON. The HTTP routes do not implement authentication; keep the service on a trusted network or put it behind an authenticated reverse proxy before exposing it beyond localhost.

### Search for a Java type

`POST /api/v1/search` retrieves the source file associated with an exact FQCN and Git reference. Use the tag name as returned by GitLab (for example, `v1.2.0`).

```sh
curl --request POST \
  --url http://127.0.0.1:3000/api/v1/search \
  --header 'Content-Type: application/json' \
  --data '{
    "fqcn": "com.example.Outer$Inner",
    "git_ref": "v1.2.0"
  }'
```

Responses:

- `200 OK` — the matching source file, returned as plain text.
- `404 Not Found` — no indexed file matches both the FQCN and Git reference; the response body describes the missing values.

The type and reference must already have been indexed. FQCN matching is exact and case-sensitive.

### GitLab tag-event webhook

`POST /webhooks/gitlab/tag-events` accepts a GitLab tag event payload, queues an indexing task for that project and reference, and responds with `202 Accepted`.

```sh
curl --request POST \
  --url http://127.0.0.1:3000/webhooks/gitlab/tag-events \
  --header 'Content-Type: application/json' \
  --data '{
    "ref": "refs/tags/v1.2.0",
    "project_id": 12345678
  }'
```

Configure a GitLab project webhook to send tag push events to this URL. The webhook handler acknowledges the event after queueing the task; indexing happens asynchronously in the background. Protect this endpoint from untrusted requests at the network layer or with a trusted proxy.

## Artificial Intelligence (AI)

AI tools were used to help write and refine the project's documentation, including the Rust documentation comments and this README.

## Licence

This project is licensed under the [MIT Licence](https://opensource.org/license/mit/).
