// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! The right-hand side: one finding, explained, with its repairs.

use crate::window::{dot, level, text, Window};
use crate::work;
use adw::prelude::*;
use gtk::glib;
use petra_checks::{Finding, Fix, Options, Outcome, Real, Scan};
use phosphor_doctor::history::{changes, History};
use phosphor_doctor::text::tame;
use phosphor_doctor::{bus, connector, demo, runner};
use serde_json::{json, Value};
use std::cell::Cell;
use std::rc::Rc;

fn column() -> (adw::Clamp, gtk::Box) {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 16);
    for m in [gtk::Box::set_margin_start, gtk::Box::set_margin_end, gtk::Box::set_margin_top] {
        m(&b, 22);
    }
    b.set_margin_bottom(30);
    (adw::Clamp::builder().maximum_size(760).child(&b).build(), b)
}

fn block(s: &str, class: &str) -> gtk::Label {
    let l = text(s, &format!("code block {class}"));
    l.set_selectable(true);
    // Selecting everything on focus looks like a mistake.
    l.set_focus_on_click(false);
    l
}

fn button(label: &str, class: &str, f: impl Fn(&gtk::Button) + 'static) -> gtk::Button {
    let b = gtk::Button::with_label(label);
    if !class.is_empty() {
        b.add_css_class(class);
    }
    b.connect_clicked(f);
    b
}

/// Buttons side by side that go to the next line when there's no room.
fn buttons(all: &[&gtk::Button]) -> gtk::FlowBox {
    let f = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).column_spacing(8).row_spacing(8).max_children_per_line(4).build();
    for b in all {
        b.set_halign(gtk::Align::Start);
        f.insert(*b, -1);
        if let Some(c) = b.parent() {
            c.set_focusable(false);
        }
    }
    f
}

/// Hears how it ended: declined, or run and with what result.
pub type Then = Box<dyn FnOnce(Value)>;

pub fn finding(w: &Rc<Window>, f: &Finding) -> gtk::Widget {
    w.cards.borrow_mut().clear();
    let (page, b) = column();
    let (class, word) = level(f.level);
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 9);
    top.append(&dot(class));
    let word = text(word, &format!("level {class}"));
    word.set_wrap(false);
    top.append(&word);
    b.append(&top);
    let t = text(&tame(&f.title), "title-2");
    t.set_selectable(false);
    b.append(&t);
    b.append(&text(&tame(&f.what), ""));
    if let Some(r) = (!demo::on()).then(|| History::open().recall(&f.id)).flatten() {
        b.append(&text(&r, "before"));
    }
    if !f.evidence.is_empty() {
        let lines = f.evidence.iter().map(|e| tame(e)).collect::<Vec<_>>().join("\n");
        let e = gtk::Expander::builder().label("What Doctor saw").expanded(f.check == "services").child(&{
            let l = block(&lines, "");
            l.set_margin_top(8);
            l
        });
        b.append(&e.build());
    }
    for x in &f.fixes {
        b.append(&repair(w, f, x));
    }
    if !f.by_hand.is_empty() {
        let card = gtk::Box::new(gtk::Orientation::Vertical, 10);
        card.add_css_class("sheet");
        card.append(&text(if f.fixes.is_empty() { "WHAT YOU CAN DO" } else { "OR BY HAND" }, "section"));
        for h in &f.by_hand {
            card.append(&text(&h.why, ""));
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let c = block(&tame(&h.command), "command");
            c.set_hexpand(true);
            row.append(&c);
            let (win, cmd) = (w.clone(), h.command.clone());
            let copy = gtk::Button::builder().icon_name("edit-copy-symbolic").tooltip_text("Copy this command").valign(gtk::Align::Center).build();
            copy.add_css_class("flat");
            copy.connect_clicked(move |_| win.copy(&cmd));
            row.append(&copy);
            card.append(&row);
        }
        card.append(&text("Paste a command in a terminal and press Enter. Doctor doesn't run these itself.", "caption dim-label"));
        b.append(&card);
    }
    page.upcast()
}

fn repair(w: &Rc<Window>, f: &Finding, x: &Fix) -> gtk::Widget {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 12);
    card.add_css_class("sheet");
    card.append(&text("DOCTOR CAN REPAIR THIS", "section"));
    card.append(&text(&x.title, "title-4"));
    card.append(&text(&tame(&x.changes), ""));
    card.append(&block(&tame(&x.job.line()), "command"));

    let g = gtk::Grid::builder().column_spacing(16).row_spacing(5).build();
    let mut parts = x.job.parts();
    if x.job.needs_root() {
        parts.insert(0, ("sudo".into(), "as administrator".into()));
    }
    for (i, (word, about)) in parts.iter().enumerate() {
        let a = text(&tame(word), "code word");
        a.set_valign(gtk::Align::Start);
        a.set_max_width_chars(26);
        g.attach(&a, 0, i as i32, 1, 1);
        let t = text(about, "dim-label");
        t.set_hexpand(true);
        g.attach(&t, 1, i as i32, 1, 1);
    }
    card.append(
        &gtk::Expander::builder()
            .label("What each word means")
            .child(&{
                g.set_margin_top(8);
                g
            })
            .build(),
    );
    let mut small = x.job.undo_text().unwrap_or(x.job.lasting_text()).to_string();
    if let Some(t) = x.job.takes() {
        small = format!("{small} {t}");
    }
    card.append(&text(&small, "caption dim-label"));

    let result = gtk::Box::new(gtk::Orientation::Vertical, 10);
    result.set_visible(false);
    let (w1, f1, x1, r1) = (w.clone(), f.clone(), x.clone(), result.clone());
    let go = button("Make this repair\u{2026}", "suggested-action", move |b| ask(&w1, &f1, &x1, b, &r1, None));
    w.cards.borrow_mut().push((go.clone(), result.clone()));
    let (w2, line) = (w.clone(), x.job.line());
    let copy = button("Copy command", "", move |_| w2.copy(&line));
    let (w3, id) = (w.clone(), f.id.clone());
    let term = button("Open in a terminal", "", move |_| w3.terminal(&id));
    term.set_tooltip_text(Some("Shows this explanation there, so you can run the command yourself"));
    card.append(&buttons(&[&go, &copy, &term]));
    card.append(&result);
    card.upcast()
}

pub fn ask(w: &Rc<Window>, f: &Finding, x: &Fix, b: &gtk::Button, result: &gtk::Box, then: Option<Then>) {
    if w.busy.get() {
        w.say("Something is still running. Wait for it to finish.");
        if let Some(t) = then {
            t(bus::err("Doctor is busy. Try again in a moment"));
        }
        return;
    }
    let how = if x.job.needs_root() {
        "Your PC asks for an administrator's password, then runs exactly this:"
    } else {
        "This runs as you, without a password:"
    };
    // Whoever asked, the person must know that it wasn't them.
    let about = if then.is_some() {
        format!("Your local AI asks for this repair, for \u{201c}{}\u{201d}. The command is Doctor's own, not the AI's. If you didn't expect this, choose Cancel.\n\n{how}", tame(&f.title))
    } else {
        how.to_string()
    };
    let d = adw::AlertDialog::new(Some(&format!("{}?", tame(&x.title))), Some(&about));
    let c = block(&tame(&x.job.line()), "command");
    // Selectable text would show up selected here, as if something were wrong with it.
    c.set_selectable(false);
    d.set_extra_child(Some(&c));
    d.add_response("cancel", "Cancel");
    d.add_response("go", "Run it");
    d.set_response_appearance("go", adw::ResponseAppearance::Suggested);
    d.set_default_response(Some("cancel"));
    d.set_close_response("cancel");
    let (w1, f, x, b, result) = (w.clone(), f.clone(), x.clone(), b.clone(), result.clone());
    let then = Cell::new(then);
    d.connect_response(None, move |_, r| {
        let then = then.take();
        if r == "go" && !w1.busy.get() {
            run(&w1, &f, &x, &b, &result, then);
        } else if let Some(t) = then {
            t(bus::ok(json!({ "ran": false, "say": "The user said no. Nothing was changed. Don't ask again." })));
        }
    });
    d.present(Some(&w.win));
}

fn run(w: &Rc<Window>, f: &Finding, x: &Fix, b: &gtk::Button, result: &gtk::Box, then: Option<Then>) {
    w.set_busy(true);
    w.changing.set(true);
    b.set_sensitive(false);
    while let Some(c) = result.first_child() {
        result.remove(&c);
    }
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    row.append(&gtk::Spinner::builder().spinning(true).build());
    row.append(&text("Working\u{2026}", ""));
    result.append(&row);
    result.set_visible(true);
    let o = Options { online: w.scan.borrow().online, denials: None };
    let (w, b, result) = (w.clone(), b.clone(), result.clone());
    let (f1, x1) = (f.clone(), x.clone());
    let f = f.clone();
    let hold = w.app.hold();
    work(
        move || {
            if demo::on() {
                return Err("This is the demo, so nothing was run.".to_string());
            }
            let d = runner::run(&x1.job, false)?;
            let after = if d.worked { runner::look_again(&f1, &x1.job, &o) } else { Ok(Some(f1.clone())) };
            History::open().tried(&f1.check, &f1.id, &f1.title, &x1.title, runner::helped(d.worked, &after));
            let told = connector::outcome(&d, &after, &Real);
            Ok((d, after, told))
        },
        move |r| {
            w.set_busy(false);
            drop(hold);
            result.remove(&row);
            let mut undo = None;
            let mut out = String::new();
            let (head, class) = match r {
                Err(e) => {
                    if let Some(t) = then {
                        t(bus::ok(json!({ "ran": false, "say": e })));
                    }
                    (e, "poor")
                }
                Ok((d, after, told)) => {
                    if let Some(t) = then {
                        t(bus::ok(told));
                    }
                    out = d.output.trim().lines().rev().take(60).collect::<Vec<_>>().into_iter().rev().map(tame).collect::<Vec<_>>().join("\n");
                    undo = changes().into_iter().find(|c| c.0.id == d.id && c.1).map(|c| c.0.id);
                    match after {
                        _ if !d.worked => ("The command reported an error, so this may not be repaired.".into(), "poor"),
                        Ok(None) => {
                            w.gone(&f);
                            ("Done. Doctor looked again, and the problem is gone.".into(), "good")
                        }
                        Ok(Some(_)) => ("The repair ran, but the problem is still there.".into(), "poor"),
                        Err(e) => (format!("Done. {e}"), "good"),
                    }
                }
            };
            result.append(&text(&head, class));
            if !out.is_empty() {
                result.append(&gtk::Expander::builder().label("What the command said").child(&block(&out, "")).build());
            }
            // Repaired: the button stays off, and the list is brought up to date on the way out.
            b.set_sensitive(class == "poor");
            let mut more = vec![];
            if class == "good" {
                let w1 = w.clone();
                more.push(button("Show what's left", "", move |_| w1.fill(None)));
            }
            if let Some(id) = undo {
                let w1 = w.clone();
                more.push(button("Take it back\u{2026}", "", move |_| crate::dialogs::undo(&w1, &id)));
            }
            if !more.is_empty() {
                result.append(&buttons(&more.iter().collect::<Vec<_>>()));
            }
            // Bring the answer into view.
            let (s, r) = (w.detail.clone(), result.clone());
            glib::timeout_add_local_once(std::time::Duration::from_millis(80), move || {
                let Some(p) = r.compute_bounds(&s) else { return };
                let (a, top, bottom) = (s.vadjustment(), p.y() as f64, (p.y() + p.height()) as f64);
                if bottom > a.page_size() - 24.0 {
                    a.set_value(a.value() + bottom - a.page_size() + 24.0);
                } else if top < 0.0 {
                    a.set_value(a.value() + top - 24.0);
                }
            });
        },
    );
}

pub fn checked(w: &Rc<Window>, s: &Scan) -> gtk::Widget {
    let (page, b) = column();
    let clean = s.findings.is_empty();
    let all = !s.checks.iter().any(|c| matches!(c.outcome, Outcome::Unknown(_)));
    b.append(&text(
        match (clean, all) {
            (true, true) => "Doctor found nothing wrong",
            (true, false) => "Nothing wrong in what Doctor could check",
            _ => "What was checked",
        },
        "title-2",
    ));
    b.append(&text("Doctor only calls something fine when it could really look at it.", "dim-label"));
    let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).build();
    list.add_css_class("boxed-list");
    for c in &s.checks {
        let (class, t) = match &c.outcome {
            Outcome::Fine(t) => ("fine", t.clone()),
            Outcome::Found(n) => ("problem", format!("{n} in the list")),
            Outcome::Unknown(t) => ("unknown", format!("Couldn't check. {t}")),
            Outcome::Absent(t) => ("absent", t.clone()),
        };
        let r = adw::ActionRow::builder()
            .title(glib::markup_escape_text(&c.title))
            .subtitle(glib::markup_escape_text(&tame(&t)))
            .activatable(false)
            .build();
        r.add_prefix(&dot(class));
        if c.id == "selinux" && class == "unknown" {
            let b = gtk::Button::builder()
                .label("Look deeper\u{2026}")
                .valign(gtk::Align::Center)
                .action_name("win.deep")
                .tooltip_text("Reads the security log. Asks for an administrator's password; changes nothing")
                .build();
            r.add_suffix(&b);
        }
        list.append(&r);
    }
    b.append(&list);
    let _ = w;
    page.upcast()
}
