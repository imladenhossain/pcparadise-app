//! PC PARADISE shop app. Screens in Rust (Dioxus); everything about the shop itself is in ../core.
mod account;
mod buy;
mod phone;
mod shop;
mod ui;

use account::{Account, Help, Notifications, Orders, Register, SignIn, Track, Wishlist};
use buy::{CartPage, Checkout, Thanks};
use dioxus::{core::spawn_forever, prelude::*};
use pcp_core::{api::{Api, Page}, cart::Cart, models::*, notices::{Notice, Notices}, search::Query, settings::Settings, store::Store};
use shop::{Categories, HomePage, List, ProductScreen, Search};
use std::sync::OnceLock;
use ui::{Icon, icon};

/// The shop's server. The new website is still on Hostinger's temporary address:
/// change this line (and publish an update) when it moves to pcparadisebd.com.
#[cfg(not(target_arch = "wasm32"))]
const SHOP_SERVER: &str = "https://merry-lightcoral-seal-44.hostingersite.com";

pub fn api() -> Api {
    static API: OnceLock<Api> = OnceLock::new();
    API.get_or_init(|| {
        #[cfg(not(target_arch = "wasm32"))]
        let base = SHOP_SERVER.to_string();
        #[cfg(target_arch = "wasm32")] // the test page is opened from the test server itself
        let base = web_sys::window().and_then(|w| w.location().origin().ok()).unwrap_or_default();
        Api::new(&base, Store::on_phone())
    })
    .clone()
}

#[derive(Clone, Debug, PartialEq, Routable)]
#[rustfmt::skip]
pub enum Route {
    #[layout(Shell)]
        #[route("/")]
        HomePage {},
        #[route("/categories")]
        Categories {},
        #[route("/search")]
        Search {},
        #[route("/list?:q&:category&:brand&:sale")]
        List { q: String, category: String, brand: String, sale: bool },
        #[route("/product/:slug")]
        ProductScreen { slug: String },
        #[route("/cart")]
        CartPage {},
        #[route("/checkout")]
        Checkout {},
        #[route("/thanks")]
        Thanks {},
        #[route("/account")]
        Account {},
        #[route("/signin")]
        SignIn {},
        #[route("/register")]
        Register {},
        #[route("/orders")]
        Orders {},
        #[route("/wishlist")]
        Wishlist {},
        #[route("/notifications")]
        Notifications {},
        #[route("/track")]
        Track {},
        #[route("/help")]
        Help {},
}
impl Route {
    pub fn category(slug: &str) -> Route {
        Route::List { q: String::new(), category: slug.into(), brand: String::new(), sale: false }
    }
}

/// A list the customer looked at: kept, so Back opens it where they left it.
#[derive(Clone, PartialEq)]
pub struct Seen {
    pub start: Query,
    pub now: Query,
    pub items: Vec<Product>,
    pub info: Results,
    pub saved: bool,
}

/// Everything the screens share.
#[derive(Clone, Copy)]
pub struct App {
    pub cart: Signal<Cart>,
    pub user: Signal<Option<User>>,
    pub wish: Signal<Vec<String>>,
    pub settings: Signal<Settings>,
    pub home: Signal<Option<Page<Home>>>,
    pub seen: Signal<Option<Seen>>,
    pub placed: Signal<Option<Placed>>,
    /// Delivery option picked in the checkout.
    pub zone: Signal<String>,
    /// Go on to the checkout after signing in.
    pub to_checkout: Signal<bool>,
    toast: Signal<(u32, String)>,
    pub notices: Signal<Notices>,
    /// The notification sliding in at the top.
    banner: Signal<(u32, Option<Notice>)>,
    /// Goes up every time the customer comes back to the app.
    pub visits: Signal<u32>,
    /// The filter panel is open: Back closes it first.
    pub sheet: Signal<bool>,
    scroll: CopyValue<Vec<(String, f64)>>,
    /// The page change comes from Back (or replaces the page): the phone's own history already knows it.
    pub back: Signal<bool>,
}

impl App {
    pub fn change_cart(mut self, f: impl FnOnce(&mut Cart)) {
        f(&mut self.cart.write());
        api().store().set("cart", &*self.cart.peek());
    }
    pub fn say(mut self, text: impl Into<String>) {
        let n = self.toast.peek().0 + 1;
        self.toast.set((n, text.into()));
    }
    /// Changes the notifications and keeps them on the phone. New unread ones become a notification of the
    /// phone itself, or slide in at the top when the customer didn't allow those.
    pub fn change_notices<T>(mut self, f: impl FnOnce(&mut Notices) -> T) -> T {
        let before = self.notices.peek().clone();
        let mut all = before.clone();
        let r = f(&mut all);
        if all != before {
            api().store().set("notices", &all);
            if let Some(n) = all.newer_than(&before).into_iter().next() {
                if !phone::show_notification(&n) {
                    let count = self.banner.peek().0 + 1;
                    self.banner.set((count, Some(n)));
                }
            }
            self.notices.set(all);
        }
        r
    }
    /// What the background check found (and showed) while the customer was away.
    fn load_notices(mut self) {
        if let Some(all) = api().store().get::<Notices>("notices").filter(|all| *all != *self.notices.peek()) {
            self.notices.set(all);
        }
    }
    /// Looks for news: the shop's announcement and the customer's orders.
    async fn check_news(self, guests: bool) {
        if let Some(a) = self.settings.peek().announcement.clone() {
            self.change_notices(|n| n.announcement(&a.text, &a.to, phone::now()));
        }
        if self.user.peek().is_some() {
            if let Ok(list) = api().orders().await {
                self.change_notices(|n| n.orders(&list, phone::now(), false, false));
            }
        }
        if guests {
            let followed = self.notices.peek().followed.clone();
            for f in followed {
                if let Ok(o) = api().track(&f.number, &f.phone).await {
                    self.change_notices(|n| n.orders(&[o], phone::now(), false, false));
                }
            }
        }
    }
    pub fn signed_in(mut self, user: Option<User>) {
        if let Some(u) = &user {
            // The list on the phone and the list in the account become one.
            let mut all = u.wishlist.clone();
            all.extend(self.wish.peek().iter().filter(|s| !u.wishlist.contains(s)).cloned());
            if all.len() != u.wishlist.len() {
                let slugs = all.clone();
                spawn_forever(async move {
                    let _ = api().save_wishlist(&slugs).await;
                });
            }
            self.keep_wish(all);
        }
        self.user.set(user);
    }
    fn keep_wish(mut self, all: Vec<String>) {
        api().store().set("wishlist", &all);
        self.wish.set(all);
    }
    pub fn toggle_wish(self, slug: &str) {
        let mut all = self.wish.peek().clone();
        let had = all.iter().any(|s| s == slug);
        if had { all.retain(|s| s != slug) } else { all.push(slug.to_string()) }
        self.say(if had { "Removed from your list" } else { "Saved to your list" });
        self.keep_wish(all.clone());
        if self.user.peek().is_some() {
            spawn_forever(async move {
                let _ = api().save_wishlist(&all).await;
            });
        }
    }
}

/// Opens a page in place of this one, so Back doesn't return here (after signing in or ordering).
pub fn replace(mut app: App, to: Route) {
    app.back.set(true);
    navigator().replace(to);
}

fn main() {
    dioxus::launch(Root);
}

#[component]
fn Root() -> Element {
    let app = use_context_provider(|| {
        let store = api().store().clone();
        App {
            cart: Signal::new(store.get("cart").unwrap_or_default()),
            user: Signal::new(None),
            wish: Signal::new(store.get("wishlist").unwrap_or_default()),
            settings: Signal::new(Settings::default()),
            home: Signal::new(None),
            seen: Signal::new(None),
            placed: Signal::new(None),
            zone: Signal::new("steadfast".into()),
            to_checkout: Signal::new(false),
            toast: Signal::new((0, String::new())),
            notices: Signal::new(store.get("notices").unwrap_or_default()),
            banner: Signal::new((0, None)),
            visits: Signal::new(0),
            sheet: Signal::new(false),
            scroll: CopyValue::new(vec![]),
            back: Signal::new(false),
        }
    });
    use_hook(phone::start_background_check);
    // Coming back to the app, maybe through a notification: look for news at once.
    phone::use_coming_back(app.visits);
    let started = use_hook(phone::now);
    let mut guests_at = use_hook(|| CopyValue::new(started));
    use_effect(move || {
        // Opening the app counts as coming back too, but that look is already under way.
        if (app.visits)() > 0 && phone::now() > started + 5 {
            app.load_notices();
            let guests = phone::now() > guests_at() + 300;
            if guests {
                guests_at.set(phone::now());
            }
            spawn(app.check_news(guests));
        }
    });
    use_future(move || async move {
        let mut app = app;
        app.settings.set(api().settings().await);
        // Once by itself; later after an order or signing in, and with the button on the Notifications page.
        if api().store().get::<bool>("asked").is_none() {
            api().store().set("asked", &true);
            phone::ask_notifications();
        }
        if let Ok(user) = api().me().await {
            app.signed_in(user);
        }
        app.check_news(true).await;
        // The copy of the catalog for quick search and for shopping without internet: once a day.
        let today = phone::day();
        if api().catalog().is_empty() || api().store().get::<u64>("catalog-day") != Some(today) {
            let old = api().catalog();
            if api().sync_catalog().await.is_ok() {
                api().store().set("catalog-day", &today);
                let slugs = app.wish.peek().clone();
                app.change_notices(|n| n.my_list(&slugs, &old, &api().catalog(), phone::now()));
            }
        }
        // While the app is open: every 5 minutes. Orders without an account every 30, the server allows only a few of those.
        for round in 1u32.. {
            phone::sleep(300).await;
            if !phone::app_is_open() {
                continue; // the background check looks for news now
            }
            let fresh = api().settings().await;
            if fresh != *app.settings.peek() {
                app.settings.set(fresh);
            }
            app.check_news(round % 6 == 0).await;
        }
    });
    rsx! {
        document::Title { "PC PARADISE" }
        document::Meta { name: "viewport", content: "width=device-width, initial-scale=1, minimum-scale=1, maximum-scale=1, user-scalable=no, viewport-fit=cover" }
        document::Stylesheet { href: asset!("/assets/main.css") }
        Router::<Route> {}
    }
}

#[component]
fn Shell() -> Element {
    let app = use_context::<App>();
    let route = use_route::<Route>();
    phone::use_back_button(app, &route);
    // Opened by tapping a notification: go to what it is about.
    use_effect(move || {
        let _ = (app.visits)();
        if let Some(page) = phone::opened_page() {
            let to = page.parse::<Route>().unwrap_or(Route::Notifications {});
            if router().current::<Route>() != to {
                navigator().push(to);
            }
        }
    });
    let key = route.to_string();
    let tab = |to: Route, name: &'static str, label: &'static str, on: bool, badge: i64| {
        rsx! {
            Link { to, class: if on { "tab on" } else { "tab" },
                span { class: "tab-icon",
                    Icon { d: name, size: 24 }
                    if badge > 0 { em { "{badge}" } }
                }
                span { "{label}" }
            }
        }
    };
    // The checkout has only its own button at the bottom.
    let tabs = route != Route::Checkout {};
    let toast = (app.toast)();
    let banner = (app.banner)();
    rsx! {
        div { class: "app",
            // One list with a key: every page starts fresh, at its own top.
            for k in [key] {
                Screen { key: "{k}", name: k.clone() }
            }
            if tabs {
                nav { class: "tabs",
                    {tab(Route::HomePage {}, icon::HOME, "Home", route == Route::HomePage {}, 0)}
                    {tab(Route::Categories {}, icon::GRID, "Categories", matches!(route, Route::Categories {} | Route::List { .. } | Route::ProductScreen { .. }), 0)}
                    {tab(Route::Wishlist {}, icon::HEART, "My list", route == Route::Wishlist {}, 0)}
                    {tab(Route::CartPage {}, icon::CART, "Cart", route == Route::CartPage {}, app.cart.read().count())}
                    {tab(Route::Account {}, icon::USER, "Account", matches!(route, Route::Account {} | Route::SignIn {} | Route::Register {} | Route::Orders {} | Route::Track {} | Route::Help {}), 0)}
                }
            }
            div { class: "top-messages", role: "status",
                for (n, b) in [banner].into_iter().filter_map(|(n, b)| Some((n, b?))) {
                    div { key: "{n}", class: "banner",
                        // Opened: it is read, and slides no longer in the way.
                        onclick: move |_| {
                            app.change_notices(|all| all.list.iter_mut().filter(|x| x.key == b.key).for_each(|x| x.read = true));
                            app.banner.clone().set((n, None));
                        },
                        ui::NoticeLink { to: b.to.clone(), Icon { d: icon::BELL, size: 22 } span { b { "{b.title}" } "{b.text}" } } }
                }
                for (n, text) in [toast].into_iter().filter(|t| t.0 > 0) {
                    div { key: "{n}", class: "toast", "{text}" }
                }
            }
        }
    }
}

/// The scrolling part of a page. Remembers how far down the customer was.
#[component]
fn Screen(name: String) -> Element {
    let mut app = use_context::<App>();
    let at = use_hook(|| app.scroll.peek().iter().find(|s| s.0 == name).map_or(0.0, |s| s.1));
    rsx! {
        main {
            class: "screen",
            onmounted: move |e| async move {
                if at > 0.0 {
                    let _ = e.scroll(dioxus::html::geometry::PixelsVector2D::new(0.0, at), ScrollBehavior::Instant).await;
                }
            },
            onscroll: move |e| {
                let y = e.scroll_top();
                let mut all = app.scroll.write();
                all.retain(|s| s.0 != name);
                all.push((name.clone(), y));
                if all.len() > 40 {
                    all.remove(0);
                }
            },
            div { class: "page", ui::Edges {} Outlet::<Route> {} }
        }
    }
}
