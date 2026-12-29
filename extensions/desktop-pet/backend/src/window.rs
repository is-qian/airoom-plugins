use crate::{render::Pet, settings::Command, Reply, Request};
use gtk::{cairo, gdk, glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::mpsc,
    time::Duration,
};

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
                    pet.borrow_mut().animation.play(action);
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
                    pet.borrow_mut().animation.play("heart");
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

pub(crate) fn run_window(
    rx: mpsc::Receiver<Request>,
    first: Option<mpsc::Sender<Reply>>,
    pet: Pet,
) {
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
                        model.borrow_mut().animation.play(&action);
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

pub(crate) fn init_display() -> bool {
    ["DISPLAY", "WAYLAND_DISPLAY"]
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|v| !v.is_empty()))
        && gtk::init().is_ok()
}
