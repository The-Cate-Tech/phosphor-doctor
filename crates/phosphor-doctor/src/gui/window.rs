// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
use crate::theme::Themer;
use crate::{detail, dialogs, with_window, work};
use adw::prelude::*;
use gtk::{gio, glib};
use petra_checks::{scan, Checked, Finding, Level, Options, Outcome, Real, Scan, CHECKS};
use phosphor_doctor::bus::{self, Bus, Request};
use phosphor_doctor::history::History;
use phosphor_doctor::settings::Settings;
use phosphor_doctor::text::when;
use phosphor_doctor::{demo, report, runner, APP_ID, BYLINE, VERSION};
use serde_json::json;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

pub struct Window {
    pub app: adw::Application,
    pub win: adw::ApplicationWindow,
    pub toasts: adw::ToastOverlay,
    pub settings: RefCell<Settings>,
    pub themer: Themer,
    pub bus: RefCell<Option<Bus>>,
    pub scan: RefCell<Scan>,
    pub busy: Cell<bool>,
    pages: gtk::Stack,
    split: adw::NavigationSplitView,
    list: gtk::ListBox,
    summary: gtk::Label,
    pub detail: gtk::ScrolledWindow,
    detail_page: adw::NavigationPage,
    progress: gtk::ProgressBar,
    progress_text: gtk::Label,
    scan_button: gtk::Button,
    actions: RefCell<Vec<gio::SimpleAction>>,
}

pub fn text(s: &str, class: &str) -> gtk::Label {
    let l = gtk::Label::builder().label(s).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).build();
    class.split(' ').filter(|c| !c.is_empty()).for_each(|c| l.add_css_class(c));
    l
}

pub fn dot(class: &str) -> gtk::Box {
    let d = gtk::Box::builder().valign(gtk::Align::Center).halign(gtk::Align::Center).build();
    d.add_css_class("dot");
    d.add_css_class(class);
    d
}

pub fn level(l: Level) -> (&'static str, &'static str) {
    match l {
        Level::Serious => ("serious", "SERIOUS"),
        Level::Problem => ("problem", "PROBLEM"),
        Level::Note => ("note", "GOOD TO KNOW"),
    }
}

/// What the row in the list stands for.
#[derive(Clone, PartialEq)]
enum Row {
    Finding(String),
    Checked,
}

impl Window {
    pub fn new(app: &adw::Application) -> Rc<Window> {
        let settings = Settings::load();
        let themer = Themer::install();
        themer.apply(&settings.look);

        let win = adw::ApplicationWindow::builder()
            .application(app)
            .title("Phosphor Doctor")
            .default_width(1060)
            .default_height(740)
            .width_request(360)
            .height_request(420)
            .build();
        let scan_button = gtk::Button::builder()
            .label("Scan again")
            .tooltip_text("Look at everything again (Ctrl+R)")
            .action_name("win.scan")
            .visible(false)
            .build();
        let header = adw::HeaderBar::new();
        header.set_title_widget(Some(&adw::WindowTitle::new("Phosphor Doctor", "")));
        header.pack_start(&scan_button);
        let menu = gio::Menu::new();
        let part = |rows: &[(&str, &str)]| {
            let m = gio::Menu::new();
            rows.iter().for_each(|(l, a)| m.append(Some(l), Some(a)));
            m
        };
        menu.append_section(None, &part(&[("Look deeper\u{2026}", "win.deep"), ("Test the internet too", "win.online")]));
        menu.append_section(None, &part(&[("History and undo", "win.history"), ("Report for asking for help", "win.report")]));
        menu.append_section(None, &part(&[("Settings", "win.settings"), ("Keyboard shortcuts", "win.keys"), ("About Phosphor Doctor", "win.about")]));
        header.pack_end(&gtk::MenuButton::builder().icon_name("open-menu-symbolic").menu_model(&menu).primary(true).tooltip_text("Menu").build());

        // First page: one big button.
        let go = gtk::Button::builder().label("Scan my system").halign(gtk::Align::Center).action_name("win.scan").build();
        go.add_css_class("pill");
        go.add_css_class("suggested-action");
        let last = History::open().last().map(|l| format!("\n\nLast scan: {}, {}", when(l.time), count(l.scan.findings.len()))).unwrap_or_default();
        let welcome = adw::StatusPage::builder()
            .icon_name(APP_ID)
            .title("Something not right?")
            .description(glib::markup_escape_text(&format!("Doctor reads what your PC already knows about itself and tells you in plain English. Looking changes nothing, and nothing leaves this PC.{last}")))
            .child(&go)
            .build();

        // Second page: looking.
        let progress = gtk::ProgressBar::builder().width_request(280).halign(gtk::Align::Center).build();
        let progress_text = text("", "dim-label");
        progress_text.set_halign(gtk::Align::Center);
        let b = gtk::Box::new(gtk::Orientation::Vertical, 14);
        b.append(&progress);
        b.append(&progress_text);
        let looking = adw::StatusPage::builder().icon_name(APP_ID).title("Looking\u{2026}").child(&b).build();

        // Third page: what was found.
        let summary = text("", "title-4");
        summary.set_margin_start(16);
        summary.set_margin_end(12);
        summary.set_margin_top(14);
        summary.set_margin_bottom(6);
        let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::Browse).build();
        list.add_css_class("navigation-sidebar");
        let side = gtk::Box::new(gtk::Orientation::Vertical, 0);
        side.append(&summary);
        side.append(&gtk::ScrolledWindow::builder().child(&list).hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).build());
        let detail = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).build();
        // On a narrow window the two parts take turns, and this is the way back.
        let back = gtk::Button::builder().label("Back to the list").halign(gtk::Align::Start).visible(false).margin_start(10).margin_top(8).build();
        back.add_css_class("flat");
        let right = gtk::Box::new(gtk::Orientation::Vertical, 0);
        right.append(&back);
        right.append(&detail);
        let detail_page = adw::NavigationPage::builder().title("Details").child(&right).build();
        let split = adw::NavigationSplitView::builder()
            .sidebar(&adw::NavigationPage::builder().title("Findings").child(&side).build())
            .content(&detail_page)
            .min_sidebar_width(270.0)
            .max_sidebar_width(380.0)
            .sidebar_width_fraction(0.34)
            .build();
        split.bind_property("collapsed", &back, "visible").sync_create().build();
        let s = split.clone();
        back.connect_clicked(move |_| s.set_show_content(false));

        let pages = gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).vexpand(true).build();
        pages.add_named(&welcome, Some("welcome"));
        pages.add_named(&looking, Some("looking"));
        pages.add_named(&split, Some("results"));

        let foot = gtk::Box::builder().spacing(8).margin_start(8).margin_end(12).margin_top(2).margin_bottom(3).build();
        let version = gtk::Button::builder().label(format!("Phosphor Doctor {VERSION}")).tooltip_text("Check for updates").build();
        version.add_css_class("flat");
        version.add_css_class("by-line");
        dialogs::update_button(&version);
        foot.append(&version);
        let by = text(BYLINE, "by-line");
        by.set_hexpand(true);
        by.set_halign(gtk::Align::End);
        by.set_wrap(false);
        by.set_ellipsize(gtk::pango::EllipsizeMode::End);
        foot.append(&by);

        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        view.set_content(Some(&pages));
        view.add_bottom_bar(&foot);
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&view));
        win.set_content(Some(&toasts));
        let narrow = adw::Breakpoint::new(adw::BreakpointCondition::parse("max-width: 720sp").unwrap());
        narrow.add_setter(&split, "collapsed", Some(&true.to_value()));
        win.add_breakpoint(narrow);

        let w = Rc::new(Window {
            app: app.clone(),
            win,
            toasts,
            settings: RefCell::new(settings),
            themer,
            bus: RefCell::default(),
            scan: RefCell::default(),
            busy: Cell::new(false),
            pages,
            split,
            list,
            summary,
            detail,
            detail_page,
            progress,
            progress_text,
            scan_button,
            actions: RefCell::default(),
        });
        w.wire();
        if w.settings.borrow().bus {
            if let Err(e) = w.link(true) {
                w.say(&format!("Phosphor Link is off: {e}"));
            }
        }
        w
    }

    fn wire(self: &Rc<Self>) {
        let act = |name: &str, keys: &[&str], f: fn(&Rc<Window>)| {
            let a = gio::SimpleAction::new(name, None);
            let w = Rc::downgrade(self);
            a.connect_activate(move |_, _| {
                if let Some(w) = w.upgrade() {
                    f(&w);
                }
            });
            self.win.add_action(&a);
            self.app.set_accels_for_action(&format!("win.{name}"), keys);
            a
        };
        let slow = vec![
            act("scan", &["<Ctrl>r", "F5"], |w| w.start(false, false)),
            act("deep", &["<Ctrl>d"], |w| w.start(true, false)),
            act("online", &[], dialogs::online),
        ];
        act("history", &["<Ctrl>h"], dialogs::history);
        act("report", &["<Ctrl>e"], dialogs::report);
        act("settings", &["<Ctrl>comma"], dialogs::settings);
        act("keys", &["<Ctrl>question"], dialogs::keys);
        act("about", &["F1"], dialogs::about);
        act("close", &["<Ctrl>w", "<Ctrl>q"], |w| w.win.close());
        *self.actions.borrow_mut() = slow;

        let w = Rc::downgrade(self);
        self.list.connect_row_selected(move |_, r| {
            let (Some(w), Some(r)) = (w.upgrade(), r) else { return };
            w.show_row(r);
        });
        // Clicking the row that's already chosen still opens it on a narrow window.
        let w = Rc::downgrade(self);
        self.list.connect_row_activated(move |_, _| {
            if let Some(w) = w.upgrade() {
                w.split.set_show_content(true);
            }
        });
        let w = Rc::downgrade(self);
        self.win.connect_close_request(move |_| {
            let Some(w) = w.upgrade().filter(|w| w.busy.get()) else { return glib::Propagation::Proceed };
            w.say("A repair is still running. Close Doctor when it's done.");
            glib::Propagation::Stop
        });
    }

    pub fn say(&self, t: &str) {
        self.toasts.add_toast(adw::Toast::builder().title(glib::markup_escape_text(t)).timeout(6).build());
    }

    /// One thing at a time: while something runs, nothing else can be started.
    pub fn set_busy(&self, on: bool) {
        self.busy.set(on);
        self.actions.borrow().iter().for_each(|a| a.set_enabled(!on));
    }

    pub fn start(self: &Rc<Self>, deep: bool, online: bool) {
        if self.busy.get() {
            return;
        }
        self.set_busy(true);
        self.progress.set_fraction(0.0);
        self.progress_text.set_label(if deep {
            "Reading the security log needs an administrator's password."
        } else {
            "Reading only. Nothing is changed."
        });
        self.pages.set_visible_child_name("looking");
        let online = online || self.settings.borrow().online;
        let w = self.clone();
        work(
            move || look(deep, online),
            move |(s, trouble)| {
                w.set_busy(false);
                if let Some(e) = trouble {
                    w.say(&e);
                }
                w.show(s);
            },
        );
    }

    pub fn show(self: &Rc<Self>, s: Scan) {
        if !demo::on() {
            History::open().note(&s);
        }
        *self.scan.borrow_mut() = s;
        self.scan_button.set_visible(true);
        self.pages.set_visible_child_name("results");
        self.fill(None);
    }

    /// Build the list again, keeping the choice where possible.
    pub fn fill(self: &Rc<Self>, choose: Option<&str>) {
        self.list.remove_all();
        let scan = self.scan.borrow().clone();
        let unknown = scan.checks.iter().filter(|c| matches!(c.outcome, Outcome::Unknown(_))).count();
        self.summary.set_label(&headline(&scan));
        for f in &scan.findings {
            let (class, word) = level(f.level);
            self.add_row(&f.id, class, &f.title, word);
        }
        let done =
            format!("{} parts checked{}", scan.checks.len() - unknown, if unknown > 0 { format!(", {unknown} couldn't be") } else { String::new() });
        self.add_row("", if unknown > 0 { "unknown" } else { "fine" }, "What was checked", &done);
        let at = choose.and_then(|id| scan.findings.iter().position(|f| f.id == id)).unwrap_or(0);
        // Choosing a row shows it; on a narrow window stay on the list until someone picks.
        if let Some(r) = self.list.row_at_index(at as i32) {
            self.list.select_row(Some(&r));
        }
        self.split.set_show_content(choose.is_some());
    }

    fn add_row(&self, id: &str, class: &str, title: &str, sub: &str) {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        b.append(&dot(class));
        let t = gtk::Box::new(gtk::Orientation::Vertical, 2);
        t.set_hexpand(true);
        t.append(&text(title, "row-title"));
        t.append(&text(sub, "caption dim-label"));
        b.append(&t);
        let r = gtk::ListBoxRow::builder().child(&b).name(id).build();
        r.update_property(&[gtk::accessible::Property::Label(&format!("{title}. {sub}"))]);
        self.list.append(&r);
    }

    fn show_row(self: &Rc<Self>, r: &gtk::ListBoxRow) {
        let id = r.widget_name().to_string();
        let row = if id.is_empty() || id == "GtkListBoxRow" { Row::Checked } else { Row::Finding(id) };
        let scan = self.scan.borrow().clone();
        let page = match &row {
            Row::Finding(id) => match scan.findings.iter().find(|f| f.id == *id) {
                Some(f) => {
                    self.detail_page.set_title(&f.title);
                    detail::finding(self, f)
                }
                None => {
                    self.detail_page.set_title("Repaired");
                    adw::StatusPage::builder().title("Repaired").description("Doctor looked again, and this problem is gone.").build().upcast()
                }
            },
            Row::Checked => {
                self.detail_page.set_title("What was checked");
                detail::checked(self, &scan)
            }
        };
        self.detail.set_child(Some(&page));
        self.detail.vadjustment().set_value(0.0);
        self.split.set_show_content(true);
    }

    /// A repair helped: take the finding off the list.
    pub fn gone(self: &Rc<Self>, f: &Finding) {
        let mut s = self.scan.borrow_mut();
        s.findings.retain(|x| x.id != f.id);
        let left = s.findings.iter().filter(|x| x.check == f.check).count();
        if let Some(c) = s.checks.iter_mut().find(|c| c.id == f.check) {
            c.outcome =
                if left > 0 { Outcome::Found(left) } else { Outcome::Fine(CHECKS.iter().find(|x| x.id == f.check).map_or("", |x| x.fine).into()) };
        }
        let now = s.clone();
        drop(s);
        self.mark_repaired(&f.id);
        self.summary.set_label(&headline(&now));
        if !demo::on() {
            History::open().note(&now);
        }
    }

    /// Keep the row, so it's clear what just changed, but show that it's dealt with.
    fn mark_repaired(&self, id: &str) {
        let mut next = self.list.first_child();
        while let Some(r) = next {
            next = r.next_sibling();
            if r.widget_name() != id {
                continue;
            }
            let Some(b) = r.first_child() else { return };
            if let Some(d) = b.first_child() {
                ["serious", "problem", "note"].iter().for_each(|c| d.remove_css_class(c));
                d.add_css_class("fine");
            }
            if let Some(l) = b.last_child().and_then(|t| t.last_child()).and_downcast::<gtk::Label>() {
                l.set_label("REPAIRED");
            }
        }
    }

    pub fn terminal(&self, id: &str) {
        let run = format!("phosphor-doctor explain {id}; exec bash");
        for (t, dash) in
            [("phosphor-terminal", "--"), ("pt-term", "--"), ("ptyxis", "--"), ("gnome-terminal", "--"), ("kgx", "--"), ("konsole", "-e")]
        {
            if std::process::Command::new(t).args([dash, "bash", "-c", &run]).stdin(std::process::Stdio::null()).spawn().is_ok() {
                return;
            }
        }
        self.say("No terminal app was found. The command can still be copied.");
    }

    pub fn copy(&self, t: &str) {
        self.win.clipboard().set_text(t);
        self.say("Copied");
    }

    // ---- Phosphor Link ---------------------------------------------------------------

    pub fn link(&self, on: bool) -> Result<(), String> {
        *self.bus.borrow_mut() = None;
        if on {
            *self.bus.borrow_mut() = Some(Bus::start(|r| with_window(move |w| w.answer(r)))?);
        }
        Ok(())
    }

    fn answer(self: &Rc<Self>, r: Request) {
        let id = r.args["id"].as_str().unwrap_or("").to_string();
        let have = self.scan.borrow().findings.iter().find(|f| f.id == id).cloned();
        let list = |s: &Scan| {
            json!({ "findings": s.findings.iter().map(|f| json!({ "id": f.id, "level": f.level, "title": f.title, "what": f.what, "repairs": f.fixes.len() })).collect::<Vec<_>>(),
            "could_not_check": s.checks.iter().filter_map(|c| match &c.outcome { Outcome::Unknown(w) => Some(json!({ "part": c.title, "why": w })), _ => None }).collect::<Vec<_>>() })
        };
        let a = match r.tool.as_str() {
            "scan" if self.busy.get() => bus::err("Doctor is busy. Try again in a moment"),
            "scan" => {
                let (w, reply, online) = (self.clone(), r.reply, self.settings.borrow().online);
                self.set_busy(true);
                work(
                    move || look(false, online).0,
                    move |s| {
                        w.set_busy(false);
                        let _ = reply.send(bus::ok(list(&s)));
                        w.show(s);
                    },
                );
                return;
            }
            "findings" => bus::ok(list(&self.scan.borrow())),
            "explain" | "propose_fix" if have.is_none() => bus::err("No finding has that id. Use scan or findings first"),
            "explain" => {
                let f = have.unwrap();
                bus::ok(json!({ "finding": f, "commands": f.fixes.iter().map(|x| x.job.line()).collect::<Vec<_>>() }))
            }
            "propose_fix" => {
                let (f, n) = (have.unwrap(), r.args["fix"].as_u64().unwrap_or(1) as usize);
                match f.fixes.get(n.wrapping_sub(1)) {
                    None => bus::err("Doctor has no such repair for this"),
                    Some(x) => {
                        self.pages.set_visible_child_name("results");
                        self.fill(Some(&id));
                        self.win.present();
                        self.say(&format!("Phosphor suggests: {}. Read it, then decide.", x.title));
                        bus::ok(json!({ "shown": true, "ran": false, "command": x.job.line() }))
                    }
                }
            }
            "report_redacted" => {
                let (s, reply) = (self.scan.borrow().clone(), r.reply);
                work(
                    move || report::write(&Real, &s, false),
                    move |t| {
                        let _ = reply.send(bus::ok(json!(t)));
                    },
                );
                return;
            }
            t => bus::err(format!("no such tool: {t}")),
        };
        let _ = r.reply.send(a);
    }
}

fn headline(s: &Scan) -> String {
    match (s.findings.iter().filter(|f| f.level < Level::Note).count(), s.findings.len()) {
        (0, 0) => "Nothing wrong found".to_string(),
        (0, _) => "Nothing is broken".to_string(),
        (1, _) => "1 thing needs attention".to_string(),
        (n, _) => format!("{n} things need attention"),
    }
}

fn count(n: usize) -> String {
    match n {
        0 => "nothing found".into(),
        1 => "1 finding".into(),
        n => format!("{n} findings"),
    }
}

/// Runs off the window's thread.
fn look(deep: bool, online: bool) -> (Scan, Option<String>) {
    let mut o = Options { online, denials: None };
    let mut trouble = None;
    if demo::on() {
        o.denials = deep.then(demo::denials);
        std::thread::sleep(std::time::Duration::from_millis(400));
        return (scan(&demo::pc(), &o, &|_| {}), None);
    }
    if deep {
        match runner::denials(false) {
            Ok(d) => o.denials = Some(d),
            Err(e) => trouble = Some(e),
        }
    }
    let n = AtomicUsize::new(0);
    let s = scan(&Real, &o, &|c: &Checked| {
        let (n, title) = (n.fetch_add(1, Ordering::Relaxed) + 1, c.title.clone());
        with_window(move |w| {
            w.progress.set_fraction(n as f64 / CHECKS.len() as f64);
            w.progress_text.set_label(&title);
        });
    });
    (s, trouble)
}
