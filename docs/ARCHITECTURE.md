# Account-based application

One Rust binary serves Axum routes, server-rendered pages and local assets. The
application uses a separate SQLite file with an application identifier and refuses
an existing workbench database. Runtime TOML sets the origin, listener, identity,
currency, registration policy and session lifetime.

Private requests derive the owner from an opaque session. Server-side POST handlers
validate origin and CSRF, perform owner-scoped operations and redirect after success.
A separate public query retrieves only public fields by a live sharing token.
SQLite foreign keys enforce ownership across joins. The private workbench is preserved
on feature/industrial-workbench and has no request path into this application.

The stateless MCP endpoint authenticates a bearer credential independently on
each HTTP request. A tool checks the digest again inside its database transaction.
The owner is resolved by the server. Build creation uses the browser's domain
validation and writes the bundle, parts and assignments in one transaction.
Preview uses the same operations with rollback. Tool output explicitly selects
fields and excludes notes, prices and share tokens.

Static export reads shared builds in a single SQLite snapshot using the same
public projection as the web application. A separate template receives only
display fields. A staged replacement of the output directory removes revoked
build pages on refresh. Publishing the directory is a separate action.

Public routes include the recent catalogue at /, search at /explore and
profiles at /@handle. Search matches public names, handles, stages, descriptions,
categories and assigned models. Results are paginated by publication time.
Featured hardware counts only publicly assigned units. The private dashboard
at /dashboard uses the signed-in account and retains /builds as an alias.
