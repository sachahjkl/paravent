# Joining a wireless network

The taskbar popup and Network and Sharing Center expose the same nearby
networks. Saved connections are a different list: an unsaved network in
range must be discoverable without typing its name. Keep the hidden network
form for networks that do not broadcast their name.

Share the scan, rows and connection actions. Keep selection, errors and
the draft key local to each open view. A signal update must not replace the
focused input. Clear the draft when the user changes networks or closes
the view. Never persist it in shell settings.

The taskbar normally leaves keyboard focus with the user's application.
While editing the masked security key, route typing and Enter to the
field, not the previously focused client. Closing the popup releases focus.

Mask each secret by default. A reversible eye button reveals only that
field. Reset visibility when the network, method or view changes.

Use the advertised security for visible networks. Open networks need no
key. WEP, WPA/WPA2 Personal and WPA3 Personal use their respective
NetworkManager key types. Reuse saved profiles without reading their keys.
For a new enterprise network, open the existing network page with the SSID
selected. A short popup cannot fit certificate and identity settings.

Use the same 802.1X form for visible and hidden networks. PEAP and TTLS
need a password and an inner authentication method. TLS needs a client
certificate and key. Verify the authentication server against the chosen
CA or system trust and a server domain. Send credentials to NetworkManager
over the system bus, never through command arguments, logs or shell settings.
Report activation failures in the form. A request accepted by NetworkManager
does not yet mean the network is connected.
