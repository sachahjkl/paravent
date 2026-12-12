# Bluetooth

The tray and Control Panel share the selected adapter and pending operations.
Device addresses can repeat across adapters. Use the BlueZ object path as the key.
Only an explicit trust action lets a device reconnect without a question.

Each view owns its search. BlueZ combines discovery sessions from different clients.
The global Discovering property cannot tell us which client started a search.
A separate bus connection gives each search a lifetime. Closing the view, switching
adapters or losing power releases it, even while StartDiscovery is in flight.
Set the visibility timeout before enabling visibility so BlueZ enforces the limit
even if the shell exits.

Pair uses the connection that registers Agent1. Asking to be the default agent
also lets the shell answer incoming requests. If policy denies that role, local
pairing still uses this agent. BlueZ has no signal for a later change of default.
Register again when the service returns.

The prompt belongs to the session, not the tray. A device can ask when no panel
is open. Bind each answer to one request and the current BlueZ owner. Reject
overlapping questions. A display notification reports digits, not permission.
Cancel outstanding questions on lock, expiry, dismissal or loss of the owner.
Never infer consent from pairing, displaying a code or a previous answer.

File exchange uses the session bus OBEX service, separate from pairing.
Only register the receiver while enabled and unlocked. Pin each request to
the service's unique bus name. Closing the prompt rejects the file. Create
a private directory per acceptance under Downloads so two senders cannot
replace one another's files. Reject path components and hidden names.

Send one regular desktop file at a time. Show the paired device, address and
file before sending. Keep the OBEX session until the transfer ends.
