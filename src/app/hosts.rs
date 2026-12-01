//! Browse by host: the list of hosts, opening the browser filtered to one.

use crate::db;
use crate::input::Key;
use crate::ui::{self, Screen, WIN_BORDER, WIN_DIM, WIN_SEL, WIN_TEXT, WIN_TITLE};

use super::{App, View};

/// The host list as shown on screen. Row 0 is "All hosts"; row n is hosts[n - 1].
pub struct HostsState {
    hosts: Vec<db::HostSummary>,
    selected: usize,
    top: usize,
}

/// Window position and column widths, shared by drawing and key handling.
struct Layout {
    top: i32,
    left: i32,
    height: i32,
    width: i32,
    visible: usize,
    name_w: usize,
    count_w: usize,
}

fn total_commands(st: &HostsState) -> i64 {
    st.hosts.iter().map(|host| host.commands).sum()
}

fn layout(scr: &Screen, st: &HostsState) -> Layout {
    let name_w = st
        .hosts
        .iter()
        .map(|host| host.hostname.chars().count() + 1 + host.username.chars().count())
        .max()
        .unwrap_or(0)
        .clamp(9, 40);
    let count_w = ui::thousands(total_commands(st)).len().max(8);
    let content = 2 + name_w + 2 + count_w + 2 + 16;
    let width = ((content + 4) as i32).min(scr.width - 4);
    let rows = st.hosts.len() + 1;
    let height = ((rows + 4) as i32).min(scr.height - 4).max(5);
    let visible = (height - 4).max(1) as usize;
    let (top, left) = ui::centered(scr, height, width);
    Layout {
        top,
        left,
        height,
        width,
        visible,
        name_w,
        count_w,
    }
}

/// Text cut or padded to exactly `width` characters.
fn fit(text: &str, width: usize) -> String {
    let cut: String = text.chars().take(width).collect();
    format!("{:<width$}", cut)
}

/// A stored UTC timestamp shown in local time, e.g. "2026-12-01 15:41".
fn local_time(stamp: Option<&str>) -> String {
    stamp
        .and_then(|text| chrono::DateTime::parse_from_rfc3339(text).ok())
        .map(|time| {
            time.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|| "never".to_string())
}

impl App {
    pub(super) fn draw_hosts(&self, scr: &mut Screen, st: &HostsState) {
        ui::desktop(scr, "~↑↓~ Select  ~Enter~ Open  ~Esc~ Menu", &self.status);
        if scr.blocked {
            return;
        }
        let lay = layout(scr, st);
        let (t, l, h, w) = (lay.top, lay.left, lay.height, lay.width);
        let inner = (w - 4).max(0) as usize;

        ui::draw_box(scr, t, l, h, w, WIN_BORDER, "Browse by Host", WIN_TITLE);
        let header = format!(
            "  {:<nw$}  {:>cw$}  {}",
            "Host",
            "Commands",
            "Last import",
            nw = lay.name_w,
            cw = lay.count_w
        );
        scr.at(t + 1, l + 2, &fit(&header, inner), WIN_DIM);
        ui::separator(scr, t + 2, l, w, WIN_BORDER);

        let mut shows_this_host = false;
        for i in 0..lay.visible {
            let idx = st.top + i;
            if idx > st.hosts.len() {
                break;
            }
            let (name, count, last, mine) = if idx == 0 {
                ("All hosts".to_string(), total_commands(st), String::new(), false)
            } else {
                let host = &st.hosts[idx - 1];
                (
                    format!("{}\\{}", host.hostname, host.username),
                    host.commands,
                    local_time(host.last_import.as_deref()),
                    host.id == self.host_id,
                )
            };
            shows_this_host |= mine;
            let marker = if mine { "* " } else { "  " };
            let text = format!(
                "{}{}  {:>cw$}  {}",
                marker,
                fit(&name, lay.name_w),
                ui::thousands(count),
                last,
                cw = lay.count_w
            );
            let style = if idx == st.selected { WIN_SEL } else { WIN_TEXT };
            scr.at(t + 3 + i as i32, l + 1, &format!(" {} ", fit(&text, inner)), style);
        }

        if shows_this_host {
            scr.at(t + h - 1, l + 2, " * this host ", WIN_BORDER);
        }
    }

    pub(super) fn hosts(&mut self) -> db::Result<()> {
        let mut st = HostsState {
            hosts: db::list_hosts(&self.conn)?,
            selected: 0,
            top: 0,
        };

        loop {
            if self.quit {
                return Ok(());
            }
            let mut scr = self.frame();

            // Keep the selection in range and on screen.
            let lay = layout(&scr, &st);
            let last = st.hosts.len();
            st.selected = st.selected.min(last);
            if st.selected < st.top {
                st.top = st.selected;
            } else if st.selected >= st.top + lay.visible {
                st.top = st.selected + 1 - lay.visible;
            }

            self.draw_view(&mut scr, &View::Hosts(&st))?;
            scr.flush(None)?;

            let Some(key) = self.wait_key()? else {
                continue;
            };
            match key {
                Key::Up => st.selected = st.selected.saturating_sub(1),
                Key::Down => st.selected += 1,
                Key::PageUp => st.selected = st.selected.saturating_sub(lay.visible),
                Key::PageDown => st.selected += lay.visible,
                Key::Home => st.selected = 0,
                Key::End => st.selected = last,
                Key::Esc => return Ok(()),
                Key::Enter => {
                    if st.selected == 0 {
                        self.browse(String::new(), None, "Command History".to_string())?;
                    } else {
                        let host = &st.hosts[st.selected - 1];
                        let id = host.id;
                        let title = format!("History: {}\\{}", host.hostname, host.username);
                        self.browse(String::new(), Some(id), title)?;
                    }
                    // Counts may have changed (edited commands are added to this host).
                    st.hosts = db::list_hosts(&self.conn)?;
                }
                _ => {}
            }
        }
    }
}