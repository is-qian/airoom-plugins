use crate::{
    desktop::Desktop,
    movement,
    render::Pet,
    settings::{Command, Settings},
    Reply, Request,
};
use gtk::{cairo, gdk, glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::mpsc,
    time::{Duration, Instant},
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

type Store = Rc<RefCell<Desktop>>;

fn save(window: &gtk::Window, store: &Store, cfg: &Settings) {
    let pos = movement::supported(window).then(|| window.position());
    store.borrow_mut().save(window.is_visible(), pos, cfg);
}

// GTK can unmap during shutdown. Only an explicit hide changes startup intent.
fn hide_pet(window: &gtk::Window, store: &Store, model: &Rc<RefCell<Pet>>) {
    let pos = movement::supported(window).then(|| window.position());
    store.borrow_mut().save(false, pos, &model.borrow().cfg);
    window.hide();
}

fn menu(window: &gtk::Window, model: &Rc<RefCell<Pet>>, store: &Store, preview: bool) -> gtk::Menu {
    let menu = gtk::Menu::new();
    let english = model.borrow().cfg.english;
    let cats = gtk::MenuItem::with_label(if english {
        "Switch cat"
    } else {
        "切换猫咪"
    });
    let choices = gtk::Menu::new();
    for (coat, (zh, en)) in [("橘子", "Ginger"), ("蓝莓", "Blueberry"), ("奶糖", "Milk")]
        .into_iter()
        .enumerate()
    {
        let item = gtk::CheckMenuItem::with_label(if english { en } else { zh });
        let selected = model.borrow().cfg.coat == coat;
        item.set_draw_as_radio(true);
        item.set_active(selected);
        item.set_sensitive(!selected);
        let pet = model.clone();
        let state = store.clone();
        let weak = window.downgrade();
        item.connect_activate(move |_| {
            if let Some(window) = weak.upgrade() {
                let mut p = pet.borrow_mut();
                let mut cfg = p.cfg.clone();
                cfg.coat = coat;
                if p.update(cfg).is_ok() {
                    save(&window, &state, &p.cfg);
                    window.queue_draw();
                }
            }
        });
        choices.append(&item);
    }
    cats.set_submenu(Some(&choices));
    menu.append(&cats);
    let chase = gtk::CheckMenuItem::with_label(if english {
        "Follow cursor"
    } else {
        "跟着鼠标走"
    });
    chase.set_active(model.borrow().cfg.chase);
    chase.set_sensitive(!model.borrow().cfg.quiet && movement::supported(window));
    let pet = model.clone();
    let state = store.clone();
    let weak = window.downgrade();
    chase.connect_toggled(move |item| {
        if let Some(window) = weak.upgrade() {
            let mut p = pet.borrow_mut();
            p.cfg.chase = item.is_active();
            save(&window, &state, &p.cfg);
        }
    });
    menu.append(&chase);
    menu.append(&gtk::SeparatorMenuItem::new());
    for (action, zh, en) in [
        ("heart", "摸摸", "Pat"),
        ("fish", "喂鱼", "Feed"),
        ("toy", "抛球", "Toss ball"),
        ("wave", "击掌", "High five"),
        ("stretch", "伸懒腰", "Stretch"),
        ("wash", "洗脸", "Wash"),
        ("tailTap", "逗尾巴", "Tickle tail"),
        ("sleep", "打盹", "Nap"),
        if preview {
            ("hide", "退出", "Quit")
        } else {
            ("hide", "收回桌宠", "Hide pet")
        },
    ] {
        let item = gtk::MenuItem::with_label(if english { en } else { zh });
        let pet = model.clone();
        let state = store.clone();
        let weak = window.downgrade();
        item.connect_activate(move |_| {
            if let Some(window) = weak.upgrade() {
                if action == "hide" {
                    hide_pet(&window, &state, &pet);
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

fn bind_events(
    window: &gtk::Window,
    model: &Rc<RefCell<Pet>>,
    store: Store,
    paused: Rc<Cell<bool>>,
    preview: bool,
) {
    window.add_events(
        gdk::EventMask::BUTTON_PRESS_MASK
            | gdk::EventMask::BUTTON_RELEASE_MASK
            | gdk::EventMask::POINTER_MOTION_MASK
            | gdk::EventMask::LEAVE_NOTIFY_MASK,
    );
    let start = Rc::new(Cell::new(None::<((f64, f64), (i32, i32))>));
    let press = start.clone();
    let pet = model.clone();
    let popup = RefCell::new(None::<gtk::Menu>);
    let state = store.clone();
    window.connect_button_press_event(move |window, event| {
        match event.button() {
            1 => press.set(Some((event.root(), window.position()))),
            3 => {
                press.set(None);
                pet.borrow_mut().carry.release();
                let m = menu(window, &pet, &state, preview);
                paused.set(true);
                let block = paused.clone();
                m.connect_deactivate(move |_| block.set(false));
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
        if let Some(((x, y), (wx, wy))) = drag.get() {
            if !e.state().contains(gdk::ModifierType::BUTTON1_MASK) {
                drag.set(None);
                pet.borrow_mut().carry.release();
                return glib::Propagation::Proceed;
            }
            let (rx, ry) = e.root();
            let (dx, dy) = (rx - x, ry - y);
            let mut p = pet.borrow_mut();
            if !p.carry.held() {
                if dx.hypot(dy) < 5. {
                    return glib::Propagation::Stop;
                }
                p.chase.reset();
                p.carry.grab((x, y));
            }
            p.carry.move_to((rx, ry));
            drop(p);
            // Keep the implicit button grab on X11 so release and reversals reach the cat.
            if movement::supported(window) {
                window.move_(wx + dx.round() as i32, wy + dy.round() as i32);
            } else {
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
    let cancel = start.clone();
    let pet = model.clone();
    window.connect_grab_broken_event(move |_, e| {
        if !e.is_keyboard() {
            cancel.set(None);
            pet.borrow_mut().carry.release();
        }
        glib::Propagation::Proceed
    });
    let clear = start.clone();
    window.connect_hide(move |_| clear.set(None));
    let pet = model.clone();
    window.connect_button_release_event(move |window, e| {
        if e.button() == 1 {
            let press = start.take();
            if pet.borrow().carry.held() {
                let mut p = pet.borrow_mut();
                p.carry.release();
                if movement::supported(window) {
                    let pos = window.position();
                    let (x, y) = movement::bounded(window, pos, p.cfg.size);
                    if pos != (x, y) {
                        window.move_(x, y);
                    }
                }
            } else if let Some(((x, y), _)) = press {
                let (rx, ry) = e.root();
                if (rx - x).hypot(ry - y) < 5. {
                    let mut pet = pet.borrow_mut();
                    let scale = 220. / pet.cfg.size as f64;
                    let (x, y) = e.position();
                    let action = match (x * scale, y * scale) {
                        (x, y) if x > 158. && y > 116. => "tailTap",
                        (_, y) if y > 151. => "wave",
                        _ => "heart",
                    };
                    pet.animation.play(action);
                    window.queue_draw();
                }
            }
        }
        glib::Propagation::Stop
    });
    let pet = model.clone();
    window.connect_delete_event(move |window, _| {
        hide_pet(window, &store, &pet);
        glib::Propagation::Stop
    });
    if preview {
        window.connect_hide(|_| gtk::main_quit());
    }
}

fn show_pet(window: &gtk::Window) {
    // A window manager can discard stacking and workspace hints on unmap.
    window.set_keep_above(true);
    window.stick();
    window.show_all();
}

pub(crate) fn run_window(
    rx: mpsc::Receiver<Request>,
    first: Option<mpsc::Sender<Reply>>,
    desktop: Desktop,
    pet: Pet,
) {
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title("airoom · Roomies");
    window.set_decorated(false);
    window.set_resizable(false);
    window.set_skip_taskbar_hint(true);
    window.set_skip_pager_hint(true);
    window.set_focus_on_map(false);
    window.set_accept_focus(false);
    window.set_app_paintable(true);
    if let Some(visual) = WidgetExt::screen(&window).and_then(|s| s.rgba_visual()) {
        window.set_visual(Some(&visual));
    }
    resize(&window, pet.cfg.size);
    let supported = movement::supported(&window);
    if let Some(pos) = desktop.position().filter(|_| supported) {
        let (x, y) = movement::bounded(&window, pos, pet.cfg.size);
        window.move_(x, y);
    }
    let store = Rc::new(RefCell::new(desktop));
    let model = Rc::new(RefCell::new(pet));
    let render = model.clone();
    window.connect_draw(move |_, ctx| {
        render.borrow().draw(ctx);
        glib::Propagation::Stop
    });
    let paused = Rc::new(Cell::new(false));
    bind_events(
        &window,
        &model,
        store.clone(),
        paused.clone(),
        first.is_none(),
    );
    let hidden = model.clone();
    window.connect_hide(move |_| {
        let mut pet = hidden.borrow_mut();
        if pet.animation.switching() {
            pet.animation.play("");
        }
        pet.chase.reset();
        pet.carry = Default::default();
        pet.animation.pause(false);
    });
    show_pet(&window);
    save(&window, &store, &model.borrow().cfg);
    let mut pointer = crate::pointer::Pointer::new();
    let status =
        move |window: &gtk::Window, store: &Store, pet: &Pet, pointer: &crate::pointer::Pointer| {
            let mut status = store.borrow().status(window.is_visible(), &pet.cfg);
            status["movable"] = supported.into();
            if window.is_visible() && pet.cfg.chase && !pet.cfg.quiet && pointer.wayland_fallback()
            {
                status["waylandFallback"] = true.into();
            }
            status
        };
    if let Some(reply) = first {
        let _ = reply.send(Ok(status(&window, &store, &model.borrow(), &pointer)));
    }
    let mut position = window.position();
    let mut moved = Instant::now();
    let mut last_frame = Instant::now();
    glib::timeout_add_local(Duration::from_millis(16), move || {
        match rx.try_recv() {
            Ok((command, reply)) => {
                let show = matches!(command, Command::Show(_))
                    || (matches!(command, Command::Restore(_))
                        && store.borrow().visible()
                        && !window.is_visible());
                let persist = matches!(
                    command,
                    Command::Pick(_) | Command::Chase(_) | Command::Update(_)
                );
                let mut cfg = model.borrow().cfg.clone();
                match command {
                    Command::Show(Some(input)) | Command::Update(input) => cfg = input,
                    Command::Sync(input) | Command::Restore(input) => {
                        cfg = input;
                        let current = model.borrow();
                        cfg.coat = current.cfg.coat;
                        cfg.chase = current.cfg.chase;
                    }
                    Command::Pick(n) => cfg.coat = n,
                    Command::Chase(on) => cfg.chase = on,
                    Command::Hide => hide_pet(&window, &store, &model),
                    Command::Play(action) if window.is_visible() => {
                        model.borrow_mut().animation.play(&action);
                        window.queue_draw();
                    }
                    _ => (),
                }
                if cfg != model.borrow().cfg {
                    let old = model.borrow().cfg.size;
                    let size = cfg.size;
                    if let Err(e) = model.borrow_mut().update(cfg) {
                        let _ = reply.send(Err(e));
                        return glib::ControlFlow::Continue;
                    }
                    if !window.is_visible() {
                        model.borrow_mut().animation.play("");
                    }
                    if old != size {
                        resize(&window, size);
                        if supported {
                            let (x, y) = movement::bounded(&window, window.position(), size);
                            window.move_(x, y);
                        }
                    }
                    window.queue_draw();
                }
                if show {
                    show_pet(&window);
                }
                if show || persist {
                    save(&window, &store, &model.borrow().cfg);
                }
                let _ = reply.send(Ok(status(&window, &store, &model.borrow(), &pointer)));
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                if window.is_visible() && supported {
                    save(&window, &store, &model.borrow().cfg);
                }
                gtk::main_quit();
                return glib::ControlFlow::Break;
            }
            Err(mpsc::TryRecvError::Empty) => (),
        }
        if window.is_visible() {
            let mut pet = model.borrow_mut();
            if pet.chase.journey.is_none()
                && !pet.carry.active()
                && !pet.animation.switching()
                && last_frame.elapsed() < Duration::from_millis(30)
            {
                return glib::ControlFlow::Continue;
            }
            last_frame = Instant::now();
            if pet.carry.held() && !supported {
                let held = WidgetExt::display(&window)
                    .default_seat()
                    .and_then(|seat| seat.pointer())
                    .zip(window.window())
                    .is_some_and(|(pointer, surface)| {
                        surface
                            .device_position(&pointer)
                            .3
                            .contains(gdk::ModifierType::BUTTON1_MASK)
                    });
                if !held {
                    pet.carry.release();
                }
            }
            if !paused.get() && !pet.carry.active() {
                movement::follow(&window, &mut pet, &mut pointer);
            } else {
                pointer.reset();
                pet.chase.reset();
            }
            if pet.tick() {
                window.queue_draw();
            }
            if supported {
                let now = window.position();
                if now != position {
                    moved = Instant::now();
                    position = now;
                } else if !pet.carry.held()
                    && store.borrow().position() != Some(now)
                    && moved.elapsed() >= Duration::from_millis(300)
                {
                    save(&window, &store, &pet.cfg);
                }
            }
        } else {
            pointer.reset();
        }
        glib::ControlFlow::Continue
    });
    gtk::main();
}

pub(crate) fn init_display() -> bool {
    let available = |name| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    if available("DISPLAY") {
        // GTK 3 can request keep-above through XWayland, but not native Wayland.
        gdk::set_allowed_backends("x11,*");
    } else if !available("WAYLAND_DISPLAY") {
        return false;
    }
    gtk::init().is_ok()
}
