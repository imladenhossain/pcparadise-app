//! Notifications inside the app: order news, the shop's announcement, and cheaper or returned products from the
//! customer's list. Everything comes from what the shop's server already answers; nothing is made up here.
use crate::{checks::taka, models::{Order, Product}, text::status_note};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const KEEP: usize = 50;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notice {
    pub key: String,
    pub title: String,
    pub text: String,
    /// Page in the app, or a link.
    pub to: String,
    /// Seconds since 1970.
    pub at: u64,
    pub read: bool,
    /// About an order: removed when the customer signs out.
    pub order: bool,
}

/// An order without an account: followed with its number and mobile number.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Followed {
    pub number: String,
    pub phone: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notices {
    /// Newest first.
    pub list: Vec<Notice>,
    pub followed: Vec<Followed>,
    statuses: BTreeMap<String, String>,
    announcement: String,
}

impl Notices {
    pub fn unread(&self) -> usize {
        self.list.iter().filter(|n| !n.read).count()
    }
    /// An order is on its way, so there is something to wait for.
    pub fn waiting(&self) -> bool {
        !self.followed.is_empty() || self.statuses.values().any(|s| !done(s))
    }
    /// Seconds until the background check should look again; None = the usual round of Android is enough. Slower with
    /// more orders without an account, because the website answers only a few questions about those.
    pub fn next_check(&self) -> Option<i64> {
        self.waiting().then(|| 300 * self.followed.len().max(1) as i64)
    }
    /// The unread ones that `before` doesn't have.
    pub fn newer_than(&self, before: &Notices) -> Vec<Notice> {
        self.list.iter().filter(|n| !n.read && !before.list.iter().any(|b| b.key == n.key)).cloned().collect()
    }
    pub fn read_all(&mut self) {
        self.list.iter_mut().for_each(|n| n.read = true);
    }
    pub fn signed_out(&mut self) {
        self.list.retain(|n| !n.order);
        self.statuses.clear();
        self.followed.clear();
    }

    fn add(&mut self, n: Notice) -> bool {
        if self.list.iter().any(|o| o.key == n.key) {
            return false;
        }
        self.list.insert(0, n);
        self.list.truncate(KEEP);
        true
    }

    /// Notes the status of every order; a changed one becomes a notification. An order seen for the first time only
    /// counts when it was just `placed` in the app: old orders of an account are not news.
    /// `read`: the customer is looking at the order right now. Gives back how many are new.
    pub fn orders(&mut self, orders: &[Order], now: u64, placed: bool, read: bool) -> usize {
        let mut new = 0;
        for o in orders {
            let number = o.number();
            let status = o.status().to_string();
            let before = self.statuses.insert(number.clone(), status.clone());
            if before.as_ref() == Some(&status) || (before.is_none() && !placed) {
                continue;
            }
            let guest = self.followed.iter().any(|f| f.number == number);
            let at = o.history.last().and_then(|h| seconds(&h.at)).unwrap_or(now).min(now);
            new += self.add(Notice {
                key: format!("order:{number}:{status}:{at}"),
                title: format!("Order {number}: {status}"),
                text: status_note(&status).into(),
                to: if guest { "/track" } else { "/orders" }.into(),
                at,
                read,
                order: true,
            }) as usize;
            if guest && done(&status) {
                self.followed.retain(|f| f.number != number);
            }
        }
        new
    }

    pub fn follow(&mut self, number: String, phone: String) {
        self.followed.retain(|f| f.number != number);
        self.followed.insert(0, Followed { number, phone });
        self.followed.truncate(3);
    }

    /// The announcement from the admin panel, once for every new text.
    pub fn announcement(&mut self, text: &str, to: &str, now: u64) -> usize {
        let text = text.trim();
        if text == self.announcement {
            return 0;
        }
        self.announcement = text.into();
        if text.is_empty() {
            return 0;
        }
        self.add(Notice { key: format!("news:{now}"), title: "News from PC PARADISE".into(), text: text.into(), to: to.into(), at: now, ..Default::default() }) as usize
    }

    /// Compares yesterday's catalog with today's, for the products on the customer's list.
    pub fn my_list(&mut self, slugs: &[String], old: &[Product], new: &[Product], now: u64) -> usize {
        let mut count = 0;
        for slug in slugs {
            let (Some(a), Some(b)) = (old.iter().find(|p| p.slug == *slug), new.iter().find(|p| p.slug == *slug)) else { continue };
            let (title, text) = if b.in_stock && !a.in_stock {
                ("Back in stock", format!("{} is available again for {}.", b.name, taka(b.price)))
            } else if b.in_stock && b.price > 0 && b.price < a.price {
                ("Price drop", format!("{} is now {} (was {}).", b.name, taka(b.price), taka(a.price)))
            } else {
                continue;
            };
            count += self.add(Notice { key: format!("list:{slug}:{now}"), title: title.into(), text, to: format!("/product/{slug}"), at: now, ..Default::default() }) as usize;
        }
        count
    }
}

fn done(status: &str) -> bool {
    matches!(status, "Delivered" | "Cancelled" | "Returned")
}

/// "2026-12-23T14:43:28.000Z" -> seconds since 1970.
pub fn seconds(iso: &str) -> Option<u64> {
    let n = |r: std::ops::Range<usize>| iso.get(r)?.parse::<i64>().ok();
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let time = n(11..13).unwrap_or(0) * 3600 + n(14..16).unwrap_or(0) * 60 + n(17..19).unwrap_or(0);
    // Days in the civil calendar, with the year starting in March.
    let y = if m <= 2 { y - 1 } else { y };
    let day = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let days = 365 * y + y / 4 - y / 100 + y / 400 + day - 719_468;
    u64::try_from(days * 86_400 + time).ok()
}

pub fn ago(at: u64, now: u64) -> String {
    let some = |n: u64, one: &str| if n == 1 { format!("1 {one} ago") } else { format!("{n} {one}s ago") };
    match now.saturating_sub(at) {
        0..60 => "Just now".into(),
        s @ 60..3600 => some(s / 60, "minute"),
        s @ 3600..86_400 => some(s / 3600, "hour"),
        s => some(s / 86_400, "day"),
    }
}
