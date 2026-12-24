# Security

## What the program exposes

- darkRGB runs a small web server for its own interface. By default it listens only on the computer it runs
  on (127.0.0.1, port 7420). It checks the `Host` and `Origin` headers, so a web page you visit cannot talk
  to it.
- With "Other devices" switched on (Settings, General, or by starting with `--lan`), it also listens on this
  computer's local-network addresses (private and link-local ones only), so another computer, a phone or a
  tablet can open the interface. If the computer is on Tailscale it listens on its Tailscale address too
  (100.64.0.0/10, and only on Tailscale's own network interface: internet providers use the same range for
  addresses their customers share), so your devices on Tailscale can open it from anywhere. They need the
  code like any other device; Tailscale's own access rules apply first. Switching Tailscale off in
  Settings, Extensions, stops darkRGB listening there. It starts and stops the moment it is switched; switching it off closes
  every other device's connection at once.
- Another device must first give a six-digit code shown on the computer (typed, or in the link a QR code
  opens). It is then handed a random token of its own in a cookie scripts cannot read, and is remembered
  until forgotten, also across restarts. Only a SHA-256 hash of each token is written to disk
  (`devices.json`, beside the shows), with the device's kind (from its browser, e.g. "iPhone · Safari"),
  its address and when it was last seen. Settings lists the remembered devices; Forget, or Forget all,
  closes their connections at once. At most 50 are kept. A new code is made at each start, for new devices
  only. Five wrong codes make that device wait a minute, and thirty from all devices together make everyone
  wait.
- The connection is plain HTTP, not encrypted: someone who can watch the traffic on that network could copy
  a cookie. The code keeps out people who are merely on the same network; it is not protection on a
  network you do not trust. Other devices are off unless you switch them on.
- A paired device can do everything the computer can with the show, except see the code, switch other
  devices on or off, forget devices, update darkRGB, or use the tempo lookup key.
- With AI assistants switched on (Settings, Extensions; off unless you switch them on), a program on this
  computer can use the tools in `crates/engine/src/assistant/tools.rs`: read and change the show's lights,
  scenes, sets and groups, keep palettes, and play scenes. An assistant's program starts `darkrgb mcp`, which
  passes each call to the darkRGB that is open, over 127.0.0.1. Other devices are refused, even paired ones, and
  so is any request a web page could send. The tools cannot change the flash limit, files, songs, settings,
  extensions, other devices or updates, and do not give out lights' addresses. What the tools return goes to
  the model the assistant uses, which may be online. Formulas an assistant writes can only do arithmetic.
- It sends lighting data to the devices you add, over UDP (DDP, sACN or Art-Net), and asks WLED devices for
  their details over HTTP.
  It looks for WLED devices with mDNS, and scans a network range only when you ask it to.
- It records nothing. Sound is analysed in memory and never written or sent anywhere.
- Shows are stored as plain JSON files in your user configuration folder. A show file from someone else is
  checked like any other input before it is opened.

## Reporting a problem

Please do not open a public issue for something that could be misused. Use GitHub's "Report a vulnerability"
button on the repository's Security tab, which reaches the maintainer privately. If that is not available,
open an issue that says only that you have a security report, and the maintainer will arrange a private way
to receive it.

There is no bounty. Reports are read and answered as time allows.

## Flashing lights

Fast flashing can trigger seizures in people with photosensitive epilepsy. Each show has a flash limit; see
the README. A way to make the lights flash fast while a show's limit is on is a bug worth reporting, in the
open.
