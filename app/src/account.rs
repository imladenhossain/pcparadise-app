//! Sign in, my orders, my list, order tracking and help.
use crate::{App, Route, api, phone, replace, ui::*};
use dioxus::prelude::*;
use pcp_core::{checks::*, models::*, notices::ago, settings::{SHOP_ADDRESSES, WHATSAPP, WHATSAPP_INTL}, text::status_note};

#[component]
pub fn Account() -> Element {
    let app = use_context::<App>();
    let mut app2 = app;
    let user = app.user.read().clone();
    let saved = app.wish.read().len();
    // How many orders: only for the number at the top, so without internet it is simply left out.
    let orders = use_resource(move || async move { if app.user.read().is_some() { api().orders().await.ok().map(|l| l.len()) } else { None } })().flatten();
    let item = |to: Route, d: &'static str, text: &'static str| rsx! { Link { to, Icon { d } span { "{text}" } Icon { d: icon::NEXT, size: 18 } } };
    rsx! {
        Bar { title: "Account" }
        if let Some(u) = &user {
            section { class: "who",
                div { class: "band",
                    Link { to: Route::Wishlist {}, b { "{saved}" } "Saved" }
                    span { class: "face", "aria-hidden": "true", {u.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()} }
                    Link { to: Route::Orders {}, b { if let Some(n) = orders { "{n}" } else { "–" } } "Orders" }
                }
                h2 { "{u.name}" } p { class: "muted", "{u.phone}" } p { class: "muted", "{u.email}" }
            }
        } else {
            section { class: "block",
                p { "Sign in to see your orders and saved addresses." }
                Link { to: Route::SignIn {}, class: "btn wide", "Sign in" }
                Link { to: Route::Register {}, class: "btn line wide", "Create an account" }
            }
        }
        nav { class: "menu",
            if user.is_some() { {item(Route::Orders {}, icon::BOX, "My orders")} }
            {item(Route::Notifications {}, icon::BELL, "Notifications")}
            {item(Route::Wishlist {}, icon::HEART, "My list")}
            {item(Route::Track {}, icon::TRUCK, "Track an order")}
            {item(Route::Help {}, icon::CHAT, "Help and contact")}
        }
        if user.is_some() {
            button { class: "btn line wide", onclick: move |_| async move {
                api().logout().await;
                app2.user.set(None);
                app.change_notices(|n| n.signed_out());
                app.say("Signed out");
            }, "Sign out" }
        }
    }
}

/// Where to go after signing in: on with the order, or to the account.
fn signed_in(mut app: App, user: Option<User>) {
    app.signed_in(user);
    phone::ask_notifications();
    let next = if *app.to_checkout.peek() { Route::Checkout {} } else { Route::Account {} };
    app.to_checkout.set(false);
    // The page before this one is the checkout or the account: simply go back to it when possible.
    if navigator().can_go_back() { phone::go_back(app) } else { replace(app, next) }
}

#[component]
pub fn SignIn() -> Element {
    let app = use_context::<App>();
    let mut login = use_signal(String::new);
    let mut password = use_signal(String::new);
    let mut code = use_signal(String::new);
    let mut ask_code = use_signal(|| false);
    let mut problem = use_signal(String::new);
    let mut busy = use_signal(|| false);
    rsx! {
        Bar { title: "Sign in", search: false }
        form { class: "block", onsubmit: move |e| {
                e.prevent_default();
                busy.set(true);
                problem.set(String::new());
                spawn(async move {
                    let (l, p, c) = (login.peek().clone(), password.peek().clone(), code.peek().clone());
                    match api().login(&l, &p, &c).await {
                        Ok(u) => signed_in(app, u),
                        Err(e) => { if e.fields.contains_key("code") { ask_code.set(true) } problem.set(e.message) }
                    }
                    busy.set(false);
                });
            },
            Field { label: "Mobile number or email", input { value: "{login}", autocomplete: "username", autocapitalize: "none", required: true, maxlength: 120, oninput: move |e| login.set(e.value()) } }
            Field { label: "Password", input { r#type: "password", value: "{password}", autocomplete: "current-password", required: true, oninput: move |e| password.set(e.value()) } }
            if ask_code() { Field { label: "Code from your authenticator app", input { inputmode: "numeric", autocomplete: "one-time-code", value: "{code}", maxlength: 20, oninput: move |e| code.set(e.value()) } } }
            if !problem().is_empty() { p { class: "out", role: "alert", "{problem}" } }
            button { class: "btn wide", disabled: busy(), if busy() { "Signing in…" } else { "Sign in" } }
            p { class: "center", a { href: api().picture("/forgot-password"), "Forgot your password?" } }
            p { class: "center", "New here? " Link { to: Route::Register {}, "Create an account" } }
        }
    }
}

#[component]
pub fn Register() -> Element {
    let app = use_context::<App>();
    let mut f = use_signal(|| [String::new(), String::new(), String::new(), String::new()]);
    let mut errors = use_signal(Fields::new);
    let mut problem = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let err = move |k: &str| errors.read().get(k).cloned();
    rsx! {
        Bar { title: "Create an account", search: false }
        form { class: "block", onsubmit: move |e| {
                e.prevent_default();
                busy.set(true);
                errors.set(Fields::new());
                problem.set(String::new());
                spawn(async move {
                    let [name, email, phone, password] = f.peek().clone();
                    match api().register(&name, &email, &phone, &password).await {
                        Ok(u) => { let mut app = app; app.signed_in(u); replace(app, if *app.to_checkout.peek() { Route::Checkout {} } else { Route::Account {} }); app.to_checkout.set(false) }
                        Err(e) => { problem.set(e.message); errors.set(e.fields) }
                    }
                    busy.set(false);
                });
            },
            Field { label: "Your name", error: err("name"), input { value: "{f.read()[0]}", autocomplete: "name", maxlength: 80, oninput: move |e| f.write()[0] = e.value() } }
            Field { label: "Email", error: err("email"), input { r#type: "email", value: "{f.read()[1]}", autocomplete: "email", maxlength: 120, oninput: move |e| f.write()[1] = e.value() } }
            Field { label: "Mobile number", error: err("phone"), input { r#type: "tel", value: "{f.read()[2]}", placeholder: "01XXXXXXXXX", autocomplete: "tel", maxlength: 20, oninput: move |e| f.write()[2] = e.value() } }
            Field { label: "Password (at least 8 characters)", error: err("password"), input { r#type: "password", value: "{f.read()[3]}", autocomplete: "new-password", oninput: move |e| f.write()[3] = e.value() } }
            if !problem().is_empty() { p { class: "out", role: "alert", "{problem}" } }
            button { class: "btn wide", disabled: busy(), if busy() { "Creating…" } else { "Create account" } }
        }
    }
}

#[component]
fn OrderCard(order: Order, #[props(default)] on_cancel: Option<EventHandler<String>>) -> Element {
    let o = order;
    let steps = ["Requested", "Confirmed", "Shipped", "Delivered"];
    let status = o.status().to_string();
    let at = steps.iter().position(|s| *s == if status == "Packed" { "Confirmed" } else { &status });
    let mut asking = use_signal(|| false);
    let day = o.created_at.get(..10).unwrap_or_default().to_string();
    rsx! {
        article { class: "block order",
            div { class: "block-head", h2 { "{o.number()}" } span { "{day}" } }
            if let Some(at) = at {
                ol { class: "steps", for (i, s) in steps.iter().enumerate() { li { class: if i <= at { "done" } else { "" }, "{s}" } } }
            } else { p { class: "out", b { "{status}" } } }
            p { class: "muted", "{status_note(&status)}" }
            for i in o.items.iter() { p { key: "{i.slug}|{i.variant:?}", "{i.qty} × {i.name}" if let Some(v) = &i.variant { " ({v})" } } }
            p { class: "total", span { "Total" } b { "{taka(o.total)}" } }
            if let Some(cancel) = on_cancel.filter(|_| o.can_cancel()) {
                if asking() {
                    p { b { "Why do you want to cancel?" } }
                    div { class: "picks",
                        for reason in ["Ordered by mistake", "Ordered the same thing twice", "Want a different product, colour or quantity", "Want to change the delivery address", "Found a better price somewhere else", "Delivery takes too long", "Don’t need it any more"] {
                            button { class: "pick", onclick: move |_| { asking.set(false); cancel.call(reason.to_string()) }, "{reason}" }
                        }
                        button { class: "btn line wide", onclick: move |_| asking.set(false), "Keep the order" }
                    }
                } else {
                    button { class: "link", onclick: move |_| asking.set(true), "Cancel order" }
                }
            }
        }
    }
}

#[component]
pub fn Orders() -> Element {
    let app = use_context::<App>();
    let mut page = use_resource(move || async move {
        let _ = (app.visits)(); // fresh again when the customer comes back, maybe through a notification
        let r = api().orders().await;
        if let Ok(list) = &r {
            app.change_notices(|n| n.orders(list, phone::now(), false, true));
        }
        r
    });
    rsx! {
        Bar { title: "My orders" }
        match page() {
            None => rsx! { Loading {} },
            Some(Err(e)) if e.status == 401 => rsx! { div { class: "empty", p { "Sign in to see your orders." } Link { to: Route::SignIn {}, class: "btn", "Sign in" } } },
            Some(Err(e)) => rsx! { Problem { error: e, retry: move |_| page.restart() } },
            Some(Ok(list)) => rsx! {
                if list.is_empty() { div { class: "empty", p { "No orders yet." } Link { to: Route::Categories {}, class: "btn", "Start shopping" } } }
                for o in list {
                    OrderCard { key: "{o.id}", order: o.clone(), on_cancel: move |reason: String| {
                        let id = o.id.clone();
                        spawn(async move {
                            match api().cancel(&id, &reason).await { Ok(()) => app.say("Order cancelled"), Err(e) => app.say(e.message) }
                            page.restart();
                        });
                    } }
                }
            },
        }
    }
}

#[component]
pub fn Wishlist() -> Element {
    let app = use_context::<App>();
    let list = use_resource(move || {
        let slugs = app.wish.read().clone();
        async move {
            let all = api().catalog();
            let mut out = vec![];
            for s in slugs {
                match all.iter().find(|p| p.slug == s) {
                    Some(p) => out.push(p.clone()),
                    None => if let Ok(p) = api().product(&s).await { out.push(p.data.product) },
                }
            }
            out
        }
    });
    rsx! {
        Bar { title: "My list" }
        match list() {
            None => rsx! { Loading {} },
            Some(l) if l.is_empty() => rsx! { div { class: "empty", Icon { d: icon::HEART, size: 84 } p { "Tap the heart on a product to keep it here" } Link { to: Route::Categories {}, class: "btn", "Start shopping" } } },
            Some(l) => rsx! { div { class: "grid", for p in l { Card { key: "{p.slug}", product: p } } } },
        }
    }
}

#[component]
pub fn Track() -> Element {
    // An order placed in this app without an account is filled in already.
    let app = use_context::<App>();
    let mine = use_hook(|| app.notices.peek().followed.first().cloned().unwrap_or_default());
    let mut number = use_signal(|| mine.number.clone());
    let mut phone = use_signal(|| mine.phone.clone());
    let mut found = use_signal(|| None::<Order>);
    let mut errors = use_signal(Fields::new);
    let mut problem = use_signal(String::new);
    let mut busy = use_signal(|| false);
    rsx! {
        Bar { title: "Track an order" }
        form { class: "block", onsubmit: move |e| {
                e.prevent_default();
                busy.set(true);
                spawn(async move {
                    let (n, p) = (number.peek().clone(), phone.peek().clone());
                    match api().track(&n, &p).await {
                        Ok(o) => { found.set(Some(o)); problem.set(String::new()); errors.set(Fields::new()) }
                        Err(e) => { found.set(None); problem.set(e.message); errors.set(e.fields) }
                    }
                    busy.set(false);
                });
            },
            Field { label: "Order number", error: errors.read().get("order").cloned(), input { value: "{number}", placeholder: "#A1B2C3", maxlength: 20, oninput: move |e| number.set(e.value()) } }
            Field { label: "Mobile number on the order", error: errors.read().get("phone").cloned(), input { r#type: "tel", value: "{phone}", placeholder: "01XXXXXXXXX", maxlength: 20, oninput: move |e| phone.set(e.value()) } }
            if !problem().is_empty() { p { class: "out", role: "alert", "{problem}" } }
            button { class: "btn wide", disabled: busy(), "Track" }
        }
        if let Some(o) = found() { OrderCard { order: o } }
    }
}

#[component]
pub fn Help() -> Element {
    let app = use_context::<App>();
    rsx! {
        Bar { title: "Help and contact" }
        section { class: "block",
            a { class: "btn wide", href: whatsapp("Hi PC PARADISE, I need help."), Icon { d: icon::CHAT } "WhatsApp {WHATSAPP}" }
            button { class: "btn line wide", onclick: move |_| phone::call(&format!("+{WHATSAPP_INTL}")), Icon { d: icon::PHONE } "Call {WHATSAPP}" }
        }
        section { class: "block", h2 { "Delivery" }
            ul { class: "ways", for d in app.settings.read().delivery() { li { key: "{d.id}", b { "{d.label}" } span { if d.charge > 0 { "from {taka(d.charge)}" } else { "Free" } } small { "{d.time} · {d.payment}" } } } }
        }
        section { class: "block", h2 { "Our shops" } for a in SHOP_ADDRESSES { p { "{a}" } } }
        p { class: "center muted", "App version {env!(\"CARGO_PKG_VERSION\")}" }
    }
}

#[component]
pub fn Notifications() -> Element {
    let app = use_context::<App>();
    // What was new when the page opened stays marked while the customer reads.
    let new = use_hook(|| app.notices.peek().list.iter().filter(|n| !n.read).map(|n| n.key.clone()).collect::<Vec<_>>());
    use_effect(move || {
        phone::clear_notifications();
        if app.notices.read().unread() > 0 {
            app.change_notices(|n| n.read_all());
        }
    });
    let list = app.notices.read().list.clone();
    let now = phone::now();
    let _ = (app.visits)(); // looked at again when the customer comes back from the phone's settings
    let off = !phone::notifications_on();
    // When Android last woke the app. Never, or not in the hour after the customer left: the phone holds it back.
    let checked = api().store().get::<u64>("checked-at");
    let blocked = api().store().get::<u64>("left-at").is_some_and(|left| now > left + 3600 && checked.is_none_or(|at| at < left));
    let mut held = use_signal(|| false);
    if blocked && !held() {
        held.set(true); // stays while the page is open
    }
    rsx! {
        Bar { title: "Notifications" }
        if off {
            section { class: "block",
                p { "Get order news and shop news also when the app is closed." }
                button { class: "btn wide", onclick: move |_| phone::notification_settings(), "Turn on notifications" }
            }
        }
        if !off && held() {
            section { class: "block",
                p { "Your phone seems to stop this app in the background, so notifications can't arrive. Open the app's settings, then set Battery to \"Unrestricted\" or \"No restrictions\", and turn on \"Autostart\" if your phone has it." }
                button { class: "btn wide", onclick: move |_| phone::app_settings(), "Open app settings" }
            }
        }
        if list.is_empty() {
            div { class: "empty", Icon { d: icon::BELL, size: 84 }
                p { "No notifications yet. Order news, shop news, and price drops on your list appear here." }
            }
        } else {
            ul { class: "notices",
                for n in list {
                    li { key: "{n.key}", class: if new.contains(&n.key) { "new" } else { "" },
                        NoticeLink { to: n.to.clone(), b { "{n.title}" } span { "{n.text}" } small { "{ago(n.at, now)}" } }
                    }
                }
            }
            button { class: "btn line wide", onclick: move |_| app.change_notices(|n| n.list.clear()), "Clear all" }
        }
        if !off {
            section { class: "block",
                p {
                    if let Some(at) = checked { "Last look for news in the background: {ago(at, now)}." } else { "The app hasn't looked for news in the background yet." }
                }
                button { class: "btn line wide",
                    onclick: move |_| {
                        phone::test_notification();
                        app.say("Go to your home screen now. The test comes in about 10 seconds.");
                    },
                    "Send a test notification"
                }
                button { class: "btn line wide", onclick: move |_| phone::app_settings(), "Battery and background settings" }
            }
        }
    }
}
