mod render;
use airoom_plugin_sdk::{error::AiRoomError, serve};
use gtk::{cairo, gdk, glib, prelude::*};
use render::Pet;
use serde_json::{json, Value};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::mpsc,
    time::Duration,
};

type Reply = Result<bool, String>;
type Request = (Command, mpsc::Sender<Reply>);

#[derive(Debug, PartialEq, Clone)]
struct Settings {
    style: usize,
    coat: usize,
    size: i32,
    mood: String,
    follow: bool,
    quiet: bool,
    alerts: bool,
    english: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            style: 0,
            coat: 0,
            size: 180,
            mood: "idle".into(),
            follow: true,
            quiet: false,
            alerts: true,
            english: false,
        }
    }
}
impl Settings {
    fn parse(p: &Value) -> Result<Self, String> {
        let number = |key: &str, default: u64, min: u64, max: u64| {
            p.get(key)
                .map_or(Some(default), Value::as_u64)
                .filter(|n| (min..=max).contains(n))
                .ok_or_else(|| format!("Invalid {key}"))
        };
        let flag = |key: &str, default| {
            p.get(key)
                .map_or(Some(default), Value::as_bool)
                .ok_or_else(|| format!("Invalid {key}"))
        };
        let mood = p["mood"]
            .as_str()
            .filter(|s| matches!(*s, "idle" | "busy" | "waiting"))
            .ok_or("Invalid mood")?;
        Ok(Self {
            style: number("style", 0, 0, 2)? as usize,
            coat: number("coat", 0, 0, 2)? as usize,
            size: number("size", 180, 90, 280)? as i32,
            mood: mood.into(),
            follow: flag("follow", true)?,
            quiet: flag("quiet", false)?,
            alerts: flag("alerts", true)?,
            english: flag("english", false)?,
        })
    }
}

#[derive(Debug, PartialEq)]
enum Command {
    Show(Option<Settings>),
    Hide,
    Status,
    Update(Settings),
    Play(String),
}

fn parse(method: &str, params: &Value) -> Result<Command, String> {
    if method != "query" {
        return Err("Unsupported method".into());
    }
    match params["action"].as_str() {
        Some("show") => Ok(Command::Show(
            params
                .get("mood")
                .map(|_| Settings::parse(params))
                .transpose()?,
        )),
        Some("hide") => Ok(Command::Hide),
        Some("status") => Ok(Command::Status),
        Some("update") => Ok(Command::Update(Settings::parse(params)?)),
        Some(action @ ("fish" | "heart" | "sleep" | "toy")) => Ok(Command::Play(action.into())),
        _ => Err("Unknown action".into()),
    }
}

fn resize(window: &gtk::Window, size: i32) {
    window.set_size_request(size, size);
    window.resize(size, size);
    let shape = cairo::Region::create();
    // Leave the transparent corners and notification area click-through.
    for (x, y, w, h) in [(32, 36, 143, 98), (49, 134, 107, 62), (155, 117, 52, 61)] {
        let _ = shape.union_rectangle(&cairo::RectangleInt::new(
            x * size / 220,
            y * size / 220,
            w * size / 220,
            h * size / 220,
        ));
    }
    window.input_shape_combine_region(Some(&shape));
}

fn menu(window: &gtk::Window, model: &Rc<RefCell<Pet>>, preview: bool) -> gtk::Menu {
    let menu = gtk::Menu::new();
    let english = model.borrow().cfg.english;
    for (action, zh, en) in [
        ("heart", "摸摸", "Pat"),
        ("fish", "喂鱼", "Feed"),
        ("toy", "抛球", "Toss ball"),
        ("sleep", "打盹", "Nap"),
        if preview {
            ("hide", "退出", "Quit")
        } else {
            ("hide", "收回桌宠", "Hide pet")
        },
    ] {
        let item = gtk::MenuItem::with_label(if english { en } else { zh });
        let pet = model.clone();
        let weak = window.downgrade();
        item.connect_activate(move |_| {
            if let Some(window) = weak.upgrade() {
                if action == "hide" {
                    window.hide();
                } else {
                    pet.borrow_mut().play(action);
                    window.queue_draw();
                }
            }
        });
        menu.append(&item);
    }
    menu.show_all();
    menu
}

fn bind_events(window: &gtk::Window, model: &Rc<RefCell<Pet>>, preview: bool) {
    window.add_events(
        gdk::EventMask::BUTTON_PRESS_MASK
            | gdk::EventMask::BUTTON_RELEASE_MASK
            | gdk::EventMask::POINTER_MOTION_MASK
            | gdk::EventMask::LEAVE_NOTIFY_MASK,
    );
    let start = Rc::new(Cell::new(None::<(f64, f64)>));
    let press = start.clone();
    let pet = model.clone();
    let popup = RefCell::new(None::<gtk::Menu>);
    window.connect_button_press_event(move |window, event| {
        match event.button() {
            1 => press.set(Some(event.root())),
            3 => {
                press.set(None);
                let m = menu(window, &pet, preview);
                m.popup_at_pointer(Some(event));
                popup.replace(Some(m));
            }
            _ => (),
        }
        glib::Propagation::Stop
    });
    let drag = start.clone();
    let pet = model.clone();
    window.connect_motion_notify_event(move |window, e| {
        if let Some((x, y)) = drag.get() {
            let (rx, ry) = e.root();
            if (rx - x).hypot(ry - y) >= 5. {
                drag.set(None);
                window.begin_move_drag(1, rx as i32, ry as i32, e.time());
            }
        } else {
            let mut p = pet.borrow_mut();
            if p.tracks() {
                let (x, y) = e.position();
                let scale = 220. / p.cfg.size as f64;
                p.gaze = (
                    ((x * scale - 104.) / 25.).clamp(-3., 3.),
                    ((y * scale - 94.) / 30.).clamp(-2., 2.),
                );
            }
        }
        glib::Propagation::Stop
    });
    let pet = model.clone();
    window.connect_leave_notify_event(move |_, _| {
        pet.borrow_mut().gaze = (0., 0.);
        glib::Propagation::Proceed
    });
    let pet = model.clone();
    window.connect_button_release_event(move |window, e| {
        if e.button() == 1 {
            if let Some((x, y)) = start.take() {
                let (rx, ry) = e.root();
                if (rx - x).hypot(ry - y) < 5. {
                    pet.borrow_mut().play("heart");
                    window.queue_draw();
                }
            }
        }
        glib::Propagation::Stop
    });
    window.connect_delete_event(|window, _| {
        window.hide();
        glib::Propagation::Stop
    });
    if preview {
        window.connect_hide(|_| gtk::main_quit());
    }
}

fn run_window(rx: mpsc::Receiver<Request>, first: Option<mpsc::Sender<Reply>>, pet: Pet) {
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title("airoom · Roomies");
    window.set_decorated(false);
    window.set_resizable(false);
    window.set_keep_above(true);
    window.set_skip_taskbar_hint(true);
    window.set_accept_focus(false);
    window.set_app_paintable(true);
    if let Some(visual) = WidgetExt::screen(&window).and_then(|s| s.rgba_visual()) {
        window.set_visual(Some(&visual));
    }
    resize(&window, pet.cfg.size);
    let model = Rc::new(RefCell::new(pet));
    let render = model.clone();
    window.connect_draw(move |_, ctx| {
        render.borrow().draw(ctx);
        glib::Propagation::Stop
    });
    bind_events(&window, &model, first.is_none());
    window.show_all();
    if let Some(reply) = first {
        let _ = reply.send(Ok(true));
    }
    glib::timeout_add_local(Duration::from_millis(40), move || {
        match rx.try_recv() {
            Ok((command, reply)) => {
                let show = matches!(command, Command::Show(_));
                match command {
                    Command::Show(Some(cfg)) | Command::Update(cfg) => {
                        let old = model.borrow().cfg.size;
                        let size = cfg.size;
                        if let Err(e) = model.borrow_mut().update(cfg) {
                            let _ = reply.send(Err(e));
                            return glib::ControlFlow::Continue;
                        }
                        if old != size {
                            resize(&window, size);
                        }
                        window.queue_draw();
                    }
                    Command::Hide => window.hide(),
                    Command::Play(action) if window.is_visible() => {
                        model.borrow_mut().play(&action);
                        window.queue_draw();
                    }
                    _ => (),
                }
                if show {
                    window.show_all();
                }
                let _ = reply.send(Ok(window.is_visible()));
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                gtk::main_quit();
                return glib::ControlFlow::Break;
            }
            Err(mpsc::TryRecvError::Empty) => (),
        }
        if window.is_visible() && model.borrow_mut().tick() {
            window.queue_draw();
        }
        glib::ControlFlow::Continue
    });
    gtk::main();
}

fn init_display() -> bool {
    ["DISPLAY", "WAYLAND_DISPLAY"]
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|v| !v.is_empty()))
        && gtk::init().is_ok()
}

fn main() -> std::io::Result<()> {
    let (tx, rx) = mpsc::channel::<Request>();
    if std::env::args().nth(1).as_deref() == Some("--preview") {
        if !init_display() {
            return Err(std::io::Error::other("No local GTK display available"));
        }
        run_window(
            rx,
            None,
            Pet::new(Settings::default()).map_err(std::io::Error::other)?,
        );
        return Ok(());
    }
    let rpc = std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .build()?
            .block_on(serve("desktop-pet", move |method, params| {
                let tx = tx.clone();
                async move {
                    let command = parse(&method, &params).map_err(AiRoomError::InvalidInput)?;
                    let (reply, response) = mpsc::channel();
                    tx.send((command, reply))
                        .map_err(|_| AiRoomError::Other("Window stopped".into()))?;
                    let visible = response
                        .recv_timeout(Duration::from_secs(4))
                        .map_err(|_| AiRoomError::Other("Window timeout".into()))?
                        .map_err(AiRoomError::Other)?;
                    Ok(json!({"visible":visible}))
                }
            }))
    });
    let mut settings = Settings::default();
    while let Ok((command, reply)) = rx.recv() {
        match command {
            Command::Show(cfg) => {
                if !init_display() {
                    let _ = reply.send(Err("No local GTK display available".into()));
                    continue;
                }
                match Pet::new(cfg.unwrap_or_else(|| settings.clone())) {
                    Ok(pet) => {
                        run_window(rx, Some(reply), pet);
                        break;
                    }
                    Err(e) => {
                        let _ = reply.send(Err(e));
                    }
                }
            }
            Command::Update(cfg) => {
                settings = cfg;
                let _ = reply.send(Ok(false));
            }
            _ => {
                let _ = reply.send(Ok(false));
            }
        }
    }
    rpc.join().unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_known_commands_and_settings() {
        assert!(parse("agent", &json!({"action":"show"})).is_err());
        for (k, v) in [
            ("coat", json!(3)),
            ("style", json!(-1)),
            ("size", json!(89)),
            ("size", json!(281)),
            ("quiet", json!(1)),
            ("mood", json!("test")),
        ] {
            let mut p = json!({"action":"update","mood":"idle"});
            p[k] = v;
            assert!(parse("query", &p).is_err());
        }
        assert!(parse(
            "query",
            &json!({"action":"update","coat":2,"mood":"waiting"})
        )
        .is_ok());
        assert_eq!(
            parse("query", &json!({"action":"toy"})),
            Ok(Command::Play("toy".into()))
        );
    }
}
