//! Dock pipeline: run `dock.crush`, lay out its HTML headless, resolve clicks.
//!
//! The windowed host (`dock-host` binary) and the headless test share this
//! code: the script is embedded once, and hit-testing goes through the same
//! `data-app` attribute walk in both.

use crush_lang_sdk::{compile::compile_crush_source, HostCapsBuilder, Runtime, Value};
use noonoo_dom::{Document, NodeId};
use noonoo_engine::Engine;
use noonoo_geometry::{Point, Size};
use noonoo_layout::MetricShaper;

/// The embedded `dock.crush` script.
pub const DOCK_SCRIPT: &str = include_str!("../dock.crush");

/// Dock window width in logical pixels.
pub const DOCK_WIDTH: f32 = 800.0;

/// Fallback dock height when the content cannot be measured.
pub const DOCK_HEIGHT_FALLBACK: f32 = 64.0;

#[derive(Debug)]
pub struct DockError(pub String);

impl std::fmt::Display for DockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DockError {}

pub type DockResult<T> = Result<T, DockError>;

fn err<T>(msg: impl Into<String>) -> DockResult<T> {
    Err(DockError(msg.into()))
}

/// One launchable app: the `.desktop` file name and its Exec as argv.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DockApp {
    pub id: String,
    pub argv: Vec<String>,
}

/// The dock script's result: the HTML to render and the app map.
#[derive(Debug, Clone)]
pub struct DockData {
    pub html: String,
    pub apps: Vec<DockApp>,
}

impl DockData {
    /// The launch argv for `id`, if the dock knows it.
    pub fn argv_for(&self, id: &str) -> Option<&[String]> {
        self.apps
            .iter()
            .find(|a| a.id == id)
            .map(|a| a.argv.as_slice())
    }
}

/// Run `dock.crush` against `apps_dir` and return the dock HTML plus the
/// app map.
///
/// The host points the fs sandbox at `apps_dir`, so inside the script
/// `"."` is that directory (the sandbox forbids absolute paths).
pub fn load_dock(apps_dir: &std::path::Path) -> DockResult<DockData> {
    let program = compile_crush_source(DOCK_SCRIPT)
        .map_err(|e| DockError(format!("dock.crush: compile failed: {e:#}")))?;
    let root = apps_dir.to_str().ok_or_else(|| {
        DockError(format!(
            "apps dir is not UTF-8: {}",
            apps_dir.display()
        ))
    })?;
    let mut caps = HostCapsBuilder::new()
        .args(vec![".".to_string()])
        .fs(true)
        .fs_root(root)
        .stdlib(true)
        .build();
    arniko_crush::register(&mut caps);
    let result = Runtime::new()
        .with_host_caps(caps)
        .run(&program)
        .map_err(|e| DockError(format!("dock.crush: run failed: {e:#}")))?;
    let Some(Value::Map(out)) = result.return_value else {
        return err("dock.crush: script returned no value");
    };
    let out = out.borrow();
    let Some(Value::Str(html)) = out.get("html") else {
        return err("dock.crush: result has no html string");
    };
    let html = html.clone();
    let Some(Value::Map(apps)) = out.get("apps") else {
        return err("dock.crush: result has no apps map");
    };
    let mut data = DockData {
        html,
        apps: Vec::new(),
    };
    for (id, v) in apps.borrow().iter() {
        let Value::Array(argv) = v else {
            return err(format!("dock.crush: app {id:?} argv is not an array"));
        };
        let mut argv_strs = Vec::new();
        for w in argv.borrow().iter() {
            let Value::Str(w) = w else {
                return err(format!("dock.crush: app {id:?} argv has a non-string word"));
            };
            argv_strs.push(w.clone());
        }
        data.apps.push(DockApp {
            id: id.clone(),
            argv: argv_strs,
        });
    }
    Ok(data)
}

/// The app id of `node` or its nearest ancestor carrying a `data-app`
/// attribute (the dock-item wrapper), if any.
pub fn app_id_for_node(dom: &Document, mut node: NodeId) -> Option<String> {
    loop {
        if let Some(app) = dom
            .node(node)
            .and_then(|n| n.as_element())
            .and_then(|e| e.attr("data-app"))
        {
            return Some(app.to_string());
        }
        match dom.tree().parent(node) {
            Some(p) => node = p,
            None => return None,
        }
    }
}

/// Headless hit-test: lay out `html` at `viewport`, hit-test `point`, and
/// return the app id under it, if any.
pub fn resolve_click(html: &str, viewport: Size, point: Point) -> Option<String> {
    let engine = Engine::from_html(html);
    let layout = engine.layout(viewport, &MetricShaper);
    let node = layout.hit_test(point)?;
    app_id_for_node(engine.dom(), node)
}

/// Center of the dock item for `app_id` in a headless layout, for a test
/// to click on. The first box belonging to the item (or its contents)
/// decides; the item's border box is the click target.
pub fn icon_center(html: &str, viewport: Size, app_id: &str) -> Option<Point> {
    let engine = Engine::from_html(html);
    let layout = engine.layout(viewport, &MetricShaper);
    for b in layout.boxes() {
        let Some(node) = b.node else { continue };
        if app_id_for_node(engine.dom(), node).as_deref() == Some(app_id) {
            let r = b.rect;
            return Some(Point::new(
                r.x + r.width / 2.0,
                r.y + r.height / 2.0,
            ));
        }
    }
    None
}

/// Content height of the dock HTML at `width`, from the `.dock` div's
/// border box. Falls back to [`DOCK_HEIGHT_FALLBACK`] when the div is
/// missing (empty dock) so the window still opens.
pub fn measure_height(html: &str, width: f32) -> f32 {
    let engine = Engine::from_html(html);
    let layout = engine.layout(Size::new(width, 600.0), &MetricShaper);
    for id in engine.dom().get_elements_by_tag_name("div") {
        let is_dock = engine
            .dom()
            .node(id)
            .and_then(|n| n.as_element())
            .is_some_and(|e| e.has_class("dock"));
        if !is_dock {
            continue;
        }
        for b in layout.boxes() {
            if b.node == Some(id) {
                let h = b.rect.y + b.rect.height + 8.0;
                return h.clamp(48.0, 200.0);
            }
        }
    }
    DOCK_HEIGHT_FALLBACK
}
