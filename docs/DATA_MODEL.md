# Account data

Accounts own inventory items, acquisition bundles and named builds. Each inventory
row describes a physical unit or a documented set. A bundle total is recorded once
and is excluded from individual part prices. Standalone prices use integer minor
units. A missing value remains unknown. Build spend reports known individual costs
only, with incomplete pricing labelled explicitly.

A build has a name, public description, stage and optional unique share token.
Assignments match the owner on both sides. Removing a build releases all its
items. Assigned items must be detached before deletion. Sessions expire and
store a digest of the browser secret, a CSRF token and the account reference.

The additive mcp_tokens table stores one token digest per account. Only the
issuance response contains the original token. Removing the row revokes access.

Profile listings are opt-in. Existing share links are unlisted on upgrade.
Public builds have a unique slug within their owner, retained across renames
and visibility changes. Switching to unlisted rotates the link. Making a
build private clears the link and hides its profile entry. Exports include
only listed builds. Re-export and redeploy to remove an old static snapshot.
