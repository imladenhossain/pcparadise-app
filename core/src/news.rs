//! Looking for news while the app is closed. Android wakes this up about every 15 minutes; it asks the shop's website
//! the same questions as the open app does.
use crate::{api::Api, notices::{Notice, Notices}};

const HOUR: u64 = 3600;

impl Api {
    /// The new notifications, already kept for the list in the app.
    pub async fn background_news(&self, now: u64) -> Vec<Notice> {
        let store = self.store();
        let mut all: Notices = store.get("notices").unwrap_or_default();
        let before = all.clone();
        // Orders: every time while one is on its way, else once an hour, to spare the battery and the website.
        let orders = all.waiting() || now >= store.get::<u64>("news-at").unwrap_or(0) + HOUR - 300;
        if orders {
            store.set("news-at", &now);
        }
        if orders && self.has_session() {
            if let Ok(list) = self.orders().await {
                all.orders(&list, now, false, false);
            }
        }
        for f in all.followed.clone() {
            if let Ok(o) = self.track(&f.number, &f.phone).await {
                all.orders(&[o], now, false, false);
            }
        }
        // Shop news: every time and at any hour, the shop itself chooses when to publish it.
        if let Some(a) = self.settings().await.announcement {
            all.announcement(&a.text, &a.to, now);
        }
        // The saved list waits until the morning in Bangladesh.
        if (9..21).contains(&((now / HOUR + 6) % 24)) {
            let slugs: Vec<String> = store.get("wishlist").unwrap_or_default();
            let today = now / (24 * HOUR);
            if !slugs.is_empty() && store.get::<u64>("catalog-day") != Some(today) {
                let old = self.catalog();
                if self.sync_catalog().await.is_ok() {
                    store.set("catalog-day", &today);
                    all.my_list(&slugs, &old, &self.catalog(), now);
                }
            }
        }
        if all != before {
            store.set("notices", &all);
        }
        all.newer_than(&before)
    }
}
