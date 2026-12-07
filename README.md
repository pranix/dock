# dock

A Plank-like launcher bar, built on Crush.

Crush builds the dock UI (HTML/CSS via `arniko-crush` caps); a thin Rust
host renders it in a real window (noonoo + winit) and launches apps on click.

## v1 scope (launcher bar)

- Host binary `dock-host`: winit window + noonoo-shell document + embedded
  Crush VM (`crush-lang-sdk` 0.8.0) with `arniko-crush` caps registered.
- `dock.crush`: reads `.desktop` files from a directory, builds the dock
  HTML with `arniko.*` caps, and returns the app map (id -> Exec argv).
- Click on an icon resolves (hit-test) to the app id; the host spawns its
  Exec. Running-app dots are for apps the dock itself launched only.
- Headless-testable: the whole pipeline (script -> HTML -> layout ->
  hit-test -> launch argv) runs without a window.

## Out of scope for v1

- Layer-shell placement (proper dock surface / reserving the screen edge).
- System-wide running-app tracking / click-to-focus (needs Wayland
  foreign-toplevel or X11 `_NET_CLIENT_LIST`; not in these crates).
- `dom.*` caps (bound to a noonoo 0.20 document; the host renders 0.21).
  v1 uses only the `arniko.*` HTML-string caps, which are version-free.

## Dependency notes

- `arniko-crush` 0.3.2 (crates.io) pins `crush-lang-sdk` 0.8.0. The host
  must use 0.8.0 too, not 0.13.0 — the types must match.
- `noonoo-winit` 0.21.0 lives outside the noonoo workspace; use a path dep
  to the local clone (`~/workspace/noonoo/integrations/noonoo-winit`).
- Host pattern: `noonoo-winit` `examples/embed.rs` (View + listener that
  queues clicks, app applies them after the event).

## Run

```sh
cargo build --bin dock-host
./target/debug/dock-host --apps ~/.local/share/applications
```

Windowed run is verified manually (CI/VM is headless); `cargo test` covers
the headless pipeline.
