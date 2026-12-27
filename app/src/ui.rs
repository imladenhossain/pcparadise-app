//! Small parts used on many screens.
use crate::{App, Route, api, phone};
use dioxus::prelude::*;
use pcp_core::{api::ApiError, checks::{taka, url_encode}, models::Product, settings::WHATSAPP_INTL};

/// Icon outlines (24 × 24).
pub mod icon {
    pub const HOME: &str = "M3 11l9-8 9 8M5 9.5V21h5v-6h4v6h5V9.5";
    pub const GRID: &str = "M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z";
    pub const CART: &str = "M2 3h3l2.6 12.4h10.6L21 7H6.2M9 20.5a1 1 0 1 1-2 0 1 1 0 0 1 2 0zM18.500 20.5a1 1 0 1 1-2 0 1 1 0 0 1 2 0z";
    pub const USER: &str = "M12 12a4.500 4.500 0 1 0 0-9 4.500 4.500 0 0 0 0 9zM3.500 21c.6-4 4-6 8.500-6s7.900 2 8.500 6";
    pub const SEARCH: &str = "M10.500 18a7.500 7.500 0 1 0 0-15 7.500 7.500 0 0 0 0 15zM16 16l5 5";
    pub const BACK: &str = "M15 4l-8 8 8 8";
    pub const NEXT: &str = "M9 5l7 7-7 7";
    pub const HEART: &str = "M12 20.500S3.500 15.500 3.500 9A4.700 4.700 0 0 1 12 6.300 4.700 4.700 0 0 1 20.500 9c0 6.500-8.500 11.500-8.500 11.500z";
    pub const FILTER: &str = "M4 6h16M7 12h10M10 18h4";
    pub const BIN: &str = "M4 7h16M9 7V4h6v3M6.500 7l1 13h9l1-13";
    pub const BOX: &str = "M3 7.500L12 3l9 4.500v9L12 21l-9-4.500zM3 7.500l9 4.500 9-4.500M12 12v9";
    pub const TRUCK: &str = "M2 6h12v10H2zM14 9.500h4l3.500 3.500v3H14M8 18a2 2 0 1 1-4 0 2 2 0 0 1 4 0zM20 18a2 2 0 1 1-4 0 2 2 0 0 1 4 0z";
    pub const CHAT: &str = "M4 20l1.300-4A8 8 0 1 1 8.500 19z";
    pub const PHONE: &str = "M5 3h4l1.500 5-2.300 1.700a13 13 0 0 0 6.100 6.100L16 13.500l5 1.500v4c0 1.100-.9 2-2 2C10.200 21 3 13.800 3 5c0-1.100.9-2 2-2z";
    pub const BELL: &str = "M6 16.500V11a6 6 0 1 1 12 0v5.500l1.500 2h-15zM10 21h4";
    pub const PLUS: &str = "M12 5v14M5 12h14";
    pub const MINUS: &str = "M5 12h14";
    pub const CHECK: &str = "M5 12.500l4.500 4.500L19 7.500";
}

#[component]
pub fn Icon(d: &'static str, #[props(default = 20)] size: u32, #[props(default = false)] solid: bool) -> Element {
    rsx! {
        svg {
            width: "{size}", height: "{size}", view_box: "0 0 24 24", "aria-hidden": "true",
            fill: if solid { "currentColor" } else { "none" },
            stroke: "currentColor", stroke_width: "1.8", stroke_linecap: "round", stroke_linejoin: "round",
            path { d }
        }
    }
}

/// Top of a page: Back, the title, and the search button.
#[component]
pub fn Bar(title: String, #[props(default = true)] search: bool) -> Element {
    let app = use_context::<App>();
    rsx! {
        header { class: "bar",
            div { class: "bar-side",
                button { class: "bar-btn", "aria-label": "Back", onclick: move |_| phone::go_back(app), Icon { d: icon::BACK, size: 22 } }
            }
            h1 { "{title}" }
            div { class: "bar-side end",
                if search {
                    Link { to: Route::Search {}, class: "bar-btn", "aria-label": "Search", Icon { d: icon::SEARCH, size: 21 } }
                    Bell {}
                }
            }
        }
    }
}

/// A product picture. Without one (or without internet) a quiet box is shown, never a broken picture.
#[component]
pub fn Picture(src: Option<String>, alt: String, #[props(default)] class: &'static str) -> Element {
    let mut broken = use_signal(|| false);
    let url = src.filter(|s| !s.is_empty()).map(|s| api().picture(&s));
    rsx! {
        span { class: "pic {class}",
            match url {
                Some(url) if !broken() => rsx! { img { src: "{url}", alt, loading: "lazy", onerror: move |_| broken.set(true) } },
                _ => rsx! { Icon { d: icon::BOX, size: 36 } },
            }
        }
    }
}

#[component]
pub fn Price(price: i64, regular: Option<i64>) -> Element {
    rsx! {
        span { class: "price", "{taka(price)}" }
        if let Some(r) = regular.filter(|r| *r > price) {
            s { class: "was", "{taka(r)}" }
        }
    }
}

#[component]
pub fn Card(product: Product) -> Element {
    let app = use_context::<App>();
    let p = product;
    let to = Route::ProductScreen { slug: p.slug.clone() };
    let saving = p.saving();
    let options = p.has_options();
    let stock = p.in_stock;
    rsx! {
        article { class: "card",
            Link { to: to.clone(), class: "card-link",
                Picture { src: p.images.first().cloned(), alt: p.name.clone() }
                if saving > 0 { span { class: "save", "Save {taka(saving)}" } }
                h3 { "{p.name}" }
            }
            Heart { slug: p.slug.clone(), class: "heart" }
            div { class: "card-foot",
              div { Price { price: p.price, regular: p.regular_price } if !stock { small { "Out of stock" } } }
              button {
                class: "plus",
                disabled: !stock,
                "aria-label": if !stock { "Out of stock" } else if options { "Choose option: {p.name}" } else { "Add to cart: {p.name}" },
                onclick: move |_| {
                    if options {
                        navigator().push(to.clone());
                    } else {
                        app.change_cart(|c| c.add(&p, None, 1));
                        app.say("Added to cart");
                    }
                },
                Icon { d: icon::PLUS, size: 22 }
              }
            }
        }
    }
}

/// Saves a product to the customer's list, or takes it off.
#[component]
pub fn Heart(slug: String, class: &'static str) -> Element {
    let app = use_context::<App>();
    let on = app.wish.read().contains(&slug);
    rsx! {
        button { class, "aria-pressed": on, "aria-label": if on { "Remove from my list" } else { "Save to my list" }, onclick: move |_| app.toggle_wish(&slug),
            Icon { d: icon::HEART, size: 21, solid: on }
        }
    }
}

/// A row of products that scrolls sideways.
#[component]
pub fn Row(title: String, products: Vec<Product>, #[props(default)] more: Option<Route>) -> Element {
    if products.is_empty() {
        return rsx! {};
    }
    rsx! {
        section { class: "plain",
            div { class: "block-head",
                h2 { "{title}" }
                if let Some(to) = more { Link { to, "See all" } }
            }
            div { class: "row", for p in products { Card { key: "{p.slug}", product: p } } }
        }
    }
}

#[component]
pub fn Loading() -> Element {
    rsx! { div { class: "wait", role: "status", "aria-label": "Loading", span { class: "spin" } } }
}

#[component]
pub fn Problem(error: ApiError, retry: EventHandler) -> Element {
    rsx! {
        div { class: "empty",
            p { "{error.message}" }
            button { class: "btn", onclick: move |_| retry.call(()), "Try again" }
        }
    }
}

#[component]
pub fn SavedNote() -> Element {
    rsx! { p { class: "saved-note", "No internet. This is a saved copy: prices and stock may have changed." } }
}

#[component]
pub fn Field(label: String, error: Option<String>, children: Element) -> Element {
    let bad = error.is_some();
    rsx! {
        label { class: if bad { "field bad" } else { "field" },
            span { "{label}" }
            {children}
            if let Some(e) = error { small { "{e}" } }
        }
    }
}

pub fn whatsapp(text: &str) -> String {
    format!("https://wa.me/{WHATSAPP_INTL}?text={}", url_encode(text))
}

/// The bell at the top, with the number of new notifications.
#[component]
pub fn Bell() -> Element {
    let n = use_context::<App>().notices.read().unread();
    rsx! {
        Link { to: Route::Notifications {}, class: "bar-btn bell", "aria-label": if n > 0 { "Notifications, {n} new" } else { "Notifications" },
            Icon { d: icon::BELL, size: 24 }
            if n > 0 { em { if n > 9 { "9+" } else { "{n}" } } }
        }
    }
}

/// Opens what a notification is about: a page of the app, or else the website.
#[component]
pub fn NoticeLink(to: String, children: Element) -> Element {
    match to.parse::<Route>() {
        Ok(route) => rsx! { Link { to: route, {children} } },
        Err(_) => rsx! { a { href: if to.starts_with("https://") { to } else { api().picture(&to) }, {children} } },
    }
}

/// Swipe inwards from the left or the right edge = Back. Phones with gesture navigation do this themselves;
/// these two strips are for phones with three buttons. They leave scrolling up and down alone (touch-action in the CSS).
#[component]
pub fn Edges() -> Element {
    let app = use_context::<App>();
    let mut start = use_signal(|| None::<(f64, f64)>);
    let point = |all: Vec<TouchPoint>| all.first().map(|t| (t.client_coordinates().x, t.client_coordinates().y));
    rsx! {
        for (side, inwards) in [("left", 1.0), ("right", -1.0)] {
            div {
                class: "edge {side}",
                ontouchstart: move |e| start.set(if e.touches().len() == 1 { point(e.touches()) } else { None }),
                ontouchcancel: move |_| start.set(None),
                ontouchend: move |e| {
                    let from = start.take();
                    if let (Some((x, y)), Some((to_x, to_y))) = (from, point(e.touches_changed())) {
                        let across = (to_x - x) * inwards;
                        if across > 50.0 && across > (to_y - y).abs() * 1.5 {
                            phone::go_back(app);
                        }
                    }
                },
            }
        }
    }
}
