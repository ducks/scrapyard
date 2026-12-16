# MCP and provider interfaces

The initial stdio server implements initialize, ping, tools/list and tools/call,
using the 2024-11-05 protocol response version. Messages are newline-delimited JSON;
stdout contains protocol output only. Tool results contain JSON text and execution
failures are marked isError. Notifications do not receive responses. Client support
must be checked against its protocol-version negotiation. HTTP MCP is not provided.

Tools: inventory_list; discover (local advertisements only); build_validate (array
of component IDs, repeated for physical quantities); build_plan (integer
budget_minor and configured workload); prices_history (component_id).

All tool operations are read-only. Database creation/migration occurs at process
startup, consistent with the CLI; no remote action occurs. The future mutation
interface must carry explicit authorization independent of provider output.
DiscoveryProvider returns Listing proposals; PlanningAgent returns a Request,
evidence and ambiguities. Neither trait conveys seller-contact/purchase authority.

Protocol references consulted during implementation:
- https://modelcontextprotocol.io/specification/2024-11-05/server/tools
- https://modelcontextprotocol.io/specification/2024-11-05/basic/transports

This is a deliberately small protocol implementation. It does not implement
resources, prompts, subscriptions, progress, cancellation, sampling or OAuth.
