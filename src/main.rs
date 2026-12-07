//! dock-host: a winit window rendering the dock, launching apps on click.
//!
//! Follows the `noonoo-winit` `examples/embed.rs` pattern: the app owns its
//! winit event loop, forwards callbacks to a [`View`], and the listener only
//! queues clicked nodes — the app resolves them to app ids and spawns the
//! Exec after the event, with its own state in hand.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

use dock::{app_id_for_node, load_dock, measure_height, DockData, DOCK_WIDTH};
use noonoo_dom::NodeId;
use noonoo_engine::Engine;
use noonoo_events::{Event, Propagation};
use noonoo_geometry::{Rect, Size};
use noonoo_shell::Host;
use noonoo_winit::{Flow, View};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::WindowId;

struct DockHost {
    view: View,
    clicks: Receiver<NodeId>,
    data: DockData,
    /// Apps this dock has launched: (app id, pid). v1 tracks them; the
    /// running-dot render is a follow-up, not part of the launch path.
    launched: Vec<(String, u32)>,
}

impl DockHost {
    fn new(apps_dir: &PathBuf) -> Result<Self, Box<dyn std::error::Error>> {
        let data = load_dock(apps_dir)?;
        let height = measure_height(&data.html, DOCK_WIDTH);
        let mut host = Host::new(Size::new(DOCK_WIDTH, height));
        host.add_chrome(
            Engine::from_html(&data.html),
            Rect::new(0.0, 0.0, DOCK_WIDTH, height),
        );

        // The listener can't borrow the app, so it queues clicked nodes.
        let (send, clicks): (Sender<NodeId>, _) = channel();
        let view = View::new("dock", host, move |node, event, _phase| {
            if let Event::Click(_) = event {
                let _ = send.send(node);
            }
            Propagation::Continue
        });
        Ok(Self {
            view,
            clicks,
            data,
            launched: Vec::new(),
        })
    }

    /// Resolve the queued clicks to app ids and launch them.
    fn drain_clicks(&mut self) {
        while let Ok(node) = self.clicks.try_recv() {
            let app_id = self
                .view
                .host()
                .layers()
                .first()
                .and_then(|layer| app_id_for_node(layer.engine().dom(), node));
            if let Some(app_id) = app_id {
                self.launch(&app_id);
            }
        }
    }

    fn launch(&mut self, app_id: &str) {
        let Some(argv) = self.data.argv_for(app_id) else {
            return;
        };
        if argv.is_empty() {
            eprintln!("dock: {app_id} has an empty argv, not launching");
            return;
        }
        match std::process::Command::new(&argv[0])
            .args(&argv[1..])
            .spawn()
        {
            Ok(child) => {
                eprintln!("dock: launched {app_id} (pid {})", child.id());
                self.launched.push((app_id.to_string(), child.id()));
            }
            Err(e) => eprintln!("dock: failed to launch {app_id}: {e}"),
        }
    }
}

impl ApplicationHandler for DockHost {
    fn can_create_surfaces(&mut self, event_loop: &dyn ActiveEventLoop) {
        self.view.can_create_surfaces(event_loop);
    }

    fn window_event(&mut self, event_loop: &dyn ActiveEventLoop, _: WindowId, event: WindowEvent) {
        // The app's own keys first (no let-chains: this crate is edition 2021).
        if let WindowEvent::KeyboardInput { event: key, .. } = &event {
            if key.state == ElementState::Pressed
                && key.logical_key == Key::Named(NamedKey::Escape)
            {
                event_loop.exit();
                return;
            }
        }
        if self.view.window_event(event) == Flow::Close {
            event_loop.exit();
        }
        self.drain_clicks();
    }

    fn about_to_wait(&mut self, _: &dyn ActiveEventLoop) {
        self.view.about_to_wait();
    }

    fn proxy_wake_up(&mut self, _: &dyn ActiveEventLoop) {
        self.view.proxy_wake_up();
    }

    fn suspended(&mut self, _: &dyn ActiveEventLoop) {
        self.view.suspended();
    }
}

fn default_apps_dir() -> String {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    format!("{home}/.local/share/applications")
}

fn print_usage() {
    eprintln!("usage: dock-host [--apps <dir>]");
    eprintln!("  --apps <dir>  directory of .desktop files (default: ~/.local/share/applications)");
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut apps_dir: Option<String> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--apps" => apps_dir = args.next(),
            "--help" | "-h" => {
                print_usage();
                return Ok(());
            }
            _ if arg.starts_with("--apps=") => {
                apps_dir = Some(arg["--apps=".len()..].to_string())
            }
            _ => {
                eprintln!("dock-host: unknown argument {arg}");
                print_usage();
                std::process::exit(2);
            }
        }
    }
    let mut apps_dir = apps_dir.unwrap_or_else(default_apps_dir);
    if let Some(rest) = apps_dir.strip_prefix("~/") {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
        apps_dir = format!("{home}/{rest}");
    }
    let app = DockHost::new(&PathBuf::from(apps_dir))?;
    EventLoop::new()?.run_app(app)?;
    Ok(())
}
