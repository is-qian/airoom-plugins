use super::{apply, hide_pet, movement, save, Pet, Settings, Store};
use gtk::{prelude::*, CheckMenuItem, Menu, MenuItem, SeparatorMenuItem};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Clone)]
struct Controls {
    window: gtk::glib::WeakRef<gtk::Window>,
    model: Rc<RefCell<Pet>>,
    store: Store,
    english: bool,
}

impl Controls {
    fn label<'a>(&self, zh: &'a str, en: &'a str) -> &'a str {
        if self.english {
            en
        } else {
            zh
        }
    }

    fn change(&self, change: impl FnOnce(&mut Settings)) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        // A notification may have arrived while the menu was open.
        let mut cfg = self.model.borrow().cfg.clone();
        change(&mut cfg);
        match apply(&window, &self.model, cfg) {
            Ok(()) => save(&window, &self.store, &self.model.borrow().cfg),
            Err(e) => eprintln!("Desktop Pet: {e}"),
        }
    }

    fn toggle(
        &self,
        menu: &Menu,
        label: &str,
        enabled: bool,
        field: fn(&mut Settings) -> &mut bool,
    ) {
        let item = CheckMenuItem::with_label(label);
        item.set_active(enabled && *field(&mut self.model.borrow().cfg.clone()));
        item.set_sensitive(enabled);
        let controls = self.clone();
        item.connect_toggled(move |item| controls.change(|cfg| *field(cfg) = item.is_active()));
        menu.append(&item);
    }

    fn play(&self, menu: &Menu, label: &str, action: &'static str) {
        let controls = self.clone();
        let item = MenuItem::with_label(label);
        item.connect_activate(move |_| {
            if let Some(window) = controls.window.upgrade() {
                controls.model.borrow_mut().animation.play(action);
                window.queue_draw();
            }
        });
        menu.append(&item);
    }

    fn custom_size(&self, paused: Rc<Cell<bool>>) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let dialog = gtk::Dialog::with_buttons(
            Some(self.label("桌宠大小（像素）", "Pet size (pixels)")),
            Some(&window),
            gtk::DialogFlags::MODAL | gtk::DialogFlags::DESTROY_WITH_PARENT,
            &[
                (self.label("取消", "Cancel"), gtk::ResponseType::Cancel),
                (self.label("应用", "Apply"), gtk::ResponseType::Ok),
            ],
        );
        dialog.set_keep_above(true);
        let adj = gtk::Adjustment::new(self.model.borrow().cfg.size.into(), 90., 280., 1., 10., 0.);
        let scale = gtk::Scale::new(gtk::Orientation::Horizontal, Some(&adj));
        scale.set_draw_value(false);
        scale.set_hexpand(true);
        let size = gtk::SpinButton::new(Some(&adj), 1., 0);
        size.set_numeric(true);
        size.set_activates_default(true);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row.set_border_width(16);
        row.set_size_request(300, -1);
        row.add(&scale);
        row.add(&size);
        dialog.content_area().add(&row);
        dialog.set_default_response(gtk::ResponseType::Ok);
        let controls = self.clone();
        dialog.connect_response(move |dialog, response| {
            if response == gtk::ResponseType::Ok {
                size.update();
                controls.change(|cfg| cfg.size = size.value_as_int().clamp(90, 280));
            }
            if response != gtk::ResponseType::DeleteEvent {
                dialog.close();
            }
        });
        let weak = dialog.downgrade();
        let id = window.connect_hide(move |_| {
            if let Some(dialog) = weak.upgrade() {
                dialog.close();
            }
        });
        let parent = window.downgrade();
        let handler = Cell::new(Some(id));
        dialog.connect_hide(move |_| {
            if let (Some(window), Some(id)) = (parent.upgrade(), handler.take()) {
                window.disconnect(id);
            }
        });
        let resume = paused.clone();
        dialog.connect_hide(move |_| resume.set(false));
        paused.set(true);
        dialog.show_all();
    }
}

fn submenu(parent: &Menu, label: &str) -> Menu {
    let item = MenuItem::with_label(label);
    let child = Menu::new();
    item.set_submenu(Some(&child));
    parent.append(&item);
    child
}

fn choice(menu: &Menu, label: &str, selected: bool, choose: impl Fn() + 'static) {
    let item = CheckMenuItem::with_label(label);
    item.set_draw_as_radio(true);
    item.set_active(selected);
    item.set_sensitive(!selected);
    item.connect_activate(move |_| choose());
    menu.append(&item);
}

pub(super) fn build(
    window: &gtk::Window,
    model: &Rc<RefCell<Pet>>,
    store: &Store,
    preview: bool,
    paused: Rc<Cell<bool>>,
) -> Menu {
    let cfg = model.borrow().cfg.clone();
    let c = Controls {
        window: window.downgrade(),
        model: model.clone(),
        store: store.clone(),
        english: cfg.english,
    };
    let t = |zh, en| c.label(zh, en);
    let menu = Menu::new();
    let actions = submenu(&menu, t("互动", "Play"));
    for (action, zh, en) in [
        ("heart", "摸摸", "Pat"),
        ("fish", "喂鱼", "Feed"),
        ("toy", "抛球", "Toss ball"),
        ("wave", "击掌", "High five"),
        ("stretch", "伸懒腰", "Stretch"),
        ("wash", "洗脸", "Wash"),
        ("tailTap", "逗尾巴", "Tickle tail"),
        ("sleep", "打盹", "Nap"),
    ] {
        c.play(&actions, t(zh, en), action);
    }
    let cats = submenu(&menu, t("切换猫咪", "Switch cat"));
    for (i, label) in [
        t("橘子", "Ginger"),
        t("蓝莓", "Blueberry"),
        t("奶糖", "Milk"),
    ]
    .into_iter()
    .enumerate()
    {
        let ctl = c.clone();
        choice(&cats, label, cfg.coat == i, move || {
            ctl.change(|cfg| cfg.coat = i)
        });
    }
    let styles = submenu(&menu, t("画风", "Style"));
    for (i, label) in [
        t("奶油软陶", "Clay"),
        t("手绘贴纸", "Sticker"),
        t("极简线稿", "Line art"),
    ]
    .into_iter()
    .enumerate()
    {
        let ctl = c.clone();
        choice(&styles, label, cfg.style == i, move || {
            ctl.change(|cfg| cfg.style = i)
        });
    }
    let sizes = submenu(&menu, &format!("{}  ·  {} px", t("大小", "Size"), cfg.size));
    for size in [90, 120, 150, 180, 220, 250, 280] {
        let ctl = c.clone();
        choice(&sizes, &format!("{size} px"), cfg.size == size, move || {
            ctl.change(|cfg| cfg.size = size)
        });
    }
    sizes.append(&SeparatorMenuItem::new());
    let custom = MenuItem::with_label(t("自定义…", "Custom…"));
    let ctl = c.clone();
    custom.connect_activate(move |_| ctl.custom_size(paused.clone()));
    sizes.append(&custom);
    use crate::sky::Background;
    let background = submenu(&menu, t("背景", "Background"));
    for (mode, label) in [
        (Background::Transparent, t("透明", "Transparent")),
        (Background::Auto, t("随时间变化", "Time of day")),
        (Background::Day, t("白天", "Day")),
        (Background::Night, t("夜晚", "Night")),
    ] {
        let ctl = c.clone();
        choice(&background, label, cfg.background == mode, move || {
            ctl.change(|cfg| cfg.background = mode)
        });
    }

    menu.append(&SeparatorMenuItem::new());
    let movable = movement::supported(window);
    c.toggle(
        &menu,
        t("目光跟随", "Track with eyes"),
        !cfg.quiet,
        |s| &mut s.follow,
    );
    c.toggle(
        &menu,
        if movable {
            t("跟着鼠标走", "Follow cursor")
        } else {
            t("跟随需要 X11", "Following requires X11")
        },
        movable && !cfg.quiet,
        |s| &mut s.chase,
    );
    c.toggle(&menu, t("减少动态", "Reduce motion"), true, |s| {
        &mut s.quiet
    });
    menu.append(&SeparatorMenuItem::new());
    c.toggle(&menu, t("消息提醒", "Alerts"), true, |s| &mut s.alerts);
    let previews = submenu(&menu, t("试播提醒动作", "Preview alerts"));
    for (action, zh, en) in [
        ("waiting", "审批", "Approval"),
        ("error", "错误", "Error"),
        ("task", "待办", "Task"),
        ("dm", "私聊", "DM"),
        ("group", "群聊", "Group"),
        ("message", "消息", "Other"),
    ] {
        c.play(&previews, t(zh, en), action);
    }
    menu.append(&SeparatorMenuItem::new());
    let hide = MenuItem::with_label(if preview {
        t("退出", "Quit")
    } else {
        t("收回桌宠", "Hide pet")
    });
    hide.connect_activate(move |_| {
        if let Some(window) = c.window.upgrade() {
            hide_pet(&window, &c.store, &c.model);
        }
    });
    menu.append(&hide);
    menu.show_all();
    menu
}
