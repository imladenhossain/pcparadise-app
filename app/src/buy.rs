//! Cart, checkout and the page after ordering.
use crate::{App, Route, api, replace, ui::*};
use dioxus::prelude::*;
use pcp_core::{api::NewOrder, checks::*, models::*, settings::{SHOP_ADDRESSES, combo_discount}};

/// Asks the server for today's prices and stock of everything in the cart.
fn use_fresh_cart(app: App) {
    use_future(move || async move {
        let mut slugs: Vec<String> = app.cart.peek().lines.iter().map(|l| l.slug.clone()).collect();
        slugs.dedup();
        let mut changed = false;
        for slug in slugs {
            match api().product(&slug).await {
                Ok(p) if !p.saved => app.change_cart(|c| changed |= c.refresh(&slug, Some(&p.data.product))),
                Err(e) if e.status == 404 => app.change_cart(|c| changed |= c.refresh(&slug, None)),
                _ => {}
            }
        }
        if changed {
            app.say("A price or stock in your cart has changed");
        }
    });
}

#[component]
pub fn CartPage() -> Element {
    let app = use_context::<App>();
    use_fresh_cart(app);
    let cart = app.cart.read().clone();
    let combo = combo_discount(cart.combo_lines(), &app.settings.read().combo());
    let can_order = cart.available().next().is_some();
    rsx! {
        Bar { title: "Cart" }
        if cart.lines.is_empty() {
            div { class: "empty", Icon { d: icon::CART, size: 84 } p { "Your cart is empty" } Link { to: Route::Categories {}, class: "btn", "Start shopping" } }
        } else {
            ul { class: "lines-list",
                for (i, l) in cart.lines.iter().cloned().enumerate() {
                    li { key: "{l.slug}|{l.variant:?}", class: if l.in_stock { "" } else { "gone" },
                        Link { to: Route::ProductScreen { slug: l.slug.clone() }, Picture { src: l.image.clone(), alt: "" } }
                        div {
                            Link { to: Route::ProductScreen { slug: l.slug.clone() }, class: "line-name", "{l.name}" }
                            if let Some(v) = &l.variant { small { "{v}" } }
                            if l.in_stock { Price { price: l.price, regular: l.regular_price } } else { b { class: "out", "Out of stock – not ordered" } }
                            div { class: "qty",
                                button { "aria-label": "One less", disabled: l.qty <= 1, onclick: move |_| app.change_cart(|c| c.set_qty(i, l.qty - 1)), Icon { d: icon::MINUS, size: 18 } }
                                span { "{l.qty}" }
                                button { "aria-label": "One more", disabled: l.qty >= pcp_core::cart::MAX_QTY, onclick: move |_| app.change_cart(|c| c.set_qty(i, l.qty + 1)), Icon { d: icon::PLUS, size: 18 } }
                                button { class: "bin", "aria-label": "Remove", onclick: move |_| app.change_cart(|c| c.remove(i)), Icon { d: icon::BIN } }
                            }
                        }
                    }
                }
            }
            if let Some((more, percent)) = combo.next {
                p { class: "combo", "Add " b { "{more} more" } if more == 1 { " accessory" } else { " different accessories" } " and save " b { "{percent}%" } "." }
            }
            section { class: "block sums",
                p { span { "Subtotal" } b { "{taka(cart.subtotal())}" } }
                if combo.amount > 0 { p { class: "off", span { "{combo.label}" } b { "−{taka(combo.amount)}" } } }
                p { class: "total", span { "Total before delivery" } b { "{taka(cart.subtotal() - combo.amount)}" } }
            }
            div { class: "buy-bar",
                button { class: "btn", disabled: !can_order, onclick: move |_| { navigator().push(Route::Checkout {}); }, "Checkout · {taka(cart.subtotal() - combo.amount)}" }
            }
        }
    }
}

#[component]
pub fn Checkout() -> Element {
    let mut app = use_context::<App>();
    use_fresh_cart(app);
    let mut form = use_signal(|| {
        let user = app.user.peek().clone().unwrap_or_default();
        Address { name: user.name, phone: user.phone, ..Default::default() }
    });
    // None = the account's default address, "" = a new address.
    let mut picked = use_signal(|| None::<String>);
    let mut note = use_signal(String::new);
    let mut email = use_signal(String::new);
    let mut code = use_signal(String::new);
    let mut coupon = use_signal(|| None::<Coupon>);
    let mut coupon_note = use_signal(String::new);
    let mut errors = use_signal(Fields::new);
    let mut busy = use_signal(|| false);
    let mut details = use_signal(|| None::<std::rc::Rc<MountedData>>);
    // The page jumps up to the fields that need attention: the order button is far below them.
    let show_errors = move || {
        if let Some(d) = details.peek().clone() {
            spawn(async move {
                let _ = d.scroll_to(ScrollBehavior::Instant).await;
            });
        }
    };
    // The account can arrive after the page opened: fill in only what is still empty.
    use_effect(move || {
        if let Some(u) = app.user.read().clone() {
            let mut f = form.write();
            if f.name.is_empty() { f.name = u.name }
            if f.phone.is_empty() { f.phone = u.phone }
        }
    });

    let cart = app.cart.read().clone();
    let user = app.user.read().clone();
    let ways = app.settings.read().delivery();
    let Some(way) = ways.iter().find(|d| d.id == *app.zone.read()).or(ways.first()).cloned() else {
        return rsx! { Bar { title: "Checkout" } div { class: "empty", p { "Ordering is closed right now. Please message us on WhatsApp." } } };
    };
    if cart.available().next().is_none() && !busy() {
        return rsx! { Bar { title: "Checkout" } div { class: "empty", p { "Your cart is empty." } Link { to: Route::Categories {}, class: "btn", "Start shopping" } } };
    }
    let pickup = way.id == "pickup";
    let saved = user.as_ref().map(|u| u.addresses.clone()).unwrap_or_default();
    let default = saved.iter().find(|a| a.is_default).or(saved.first()).map(|a| a.id.clone()).unwrap_or_default();
    let pick = picked().unwrap_or(default);
    let using = saved.iter().find(|a| !pickup && a.id == pick).cloned();
    let combo = combo_discount(cart.combo_lines(), &app.settings.read().combo());
    let discount = coupon().map_or(combo.amount, |c| c.discount);
    let discount_label = coupon().map_or(combo.label.clone(), |c| c.label);
    let total = cart.subtotal() - discount + way.charge;
    let err = move |k: &str| errors.read().get(k).cloned();
    let use_new = using.is_none();

    let zone = way.id.clone();
    let chosen = using.clone();
    let place = move |_| {
        let address = chosen.clone().unwrap_or_else(|| form.peek().clone());
        let mail = if app.user.peek().is_some() { String::new() } else { email.peek().trim().to_string() };
        let mut wrong = address_problems(&address, pickup);
        if !mail.is_empty() && !email_ok(&mail) {
            wrong.insert("email".into(), "Enter a valid email address.".into());
        }
        if !wrong.is_empty() {
            if chosen.is_some() { picked.set(Some(String::new())); form.set(Address { id: String::new(), ..address }) }
            errors.set(wrong);
            app.say("Please check your details");
            show_errors();
            return;
        }
        errors.set(Fields::new());
        busy.set(true);
        let order = NewOrder {
            zone: zone.clone(), address, note: note.peek().clone(), email: mail,
            coupon: coupon.peek().as_ref().filter(|c| c.amount > 0).map(|c| c.code.clone()).unwrap_or_default(),
            save_address: app.user.peek().is_some() && chosen.is_none() && !pickup,
        };
        spawn(async move {
            let cart = app.cart.peek().clone();
            match api().place_order(&order, &cart).await {
                Ok(p) => {
                    if p.user.is_some() { app.signed_in(p.user.clone()) }
                    app.change_notices(|n| {
                        if app.user.peek().is_none() {
                            n.follow(p.order.number(), order.address.phone.clone());
                        }
                        n.orders(std::slice::from_ref(&p.order), crate::phone::now(), true, true)
                    });
                    crate::phone::ask_notifications();
                    app.placed.set(Some(p));
                    replace(app, Route::Thanks {});
                    app.change_cart(|c| c.lines.clear());
                }
                Err(e) => {
                    busy.set(false);
                    if let Some(c) = e.fields.get("coupon") { coupon.set(None); coupon_note.set(c.clone()) }
                    if ["name", "phone", "line", "area", "district", "email"].iter().any(|k| e.fields.contains_key(*k)) { show_errors() }
                    errors.set(e.fields);
                    // No answer: the order may still have arrived. Never invite a second one blindly.
                    app.say(if e.status == 0 { "No answer from the shop. Check My orders or ask us on WhatsApp before ordering again.".into() } else { e.message });
                }
            }
        });
    };
    let apply = move |_| {
        let c = code.peek().trim().to_string();
        if c.is_empty() { return }
        spawn(async move {
            let phone = form.peek().phone.clone();
            let cart = app.cart.peek().clone();
            match api().check_coupon(&c, &phone, &cart).await {
                Ok(c) => {
                    coupon_note.set(if c.combo_better { "Your bundle discount is bigger, so we kept it.".into() } else { "Code applied.".into() });
                    coupon.set(Some(c));
                }
                Err(e) => { coupon.set(None); coupon_note.set(e.message) }
            }
        });
    };
    rsx! {
        Bar { title: "Checkout", search: false }
        if user.is_none() {
            p { class: "hint", "Have an account? " button { class: "link", onclick: move |_| { app.to_checkout.set(true); navigator().push(Route::SignIn {}); }, "Sign in" } " to use your saved address. You can also order without one." }
        }
        section { class: "block", h2 { "1. Delivery" }
            div { class: "picks", role: "radiogroup", "aria-label": "Delivery",
                for d in ways.clone() {
                    button { key: "{d.id}", role: "radio", "aria-checked": d.id == way.id, class: if d.id == way.id { "pick on" } else { "pick" },
                        onclick: move |_| { app.zone.set(d.id.clone()); errors.set(Fields::new()) },
                        b { "{d.label}" } span { if d.charge > 0 { "from {taka(d.charge)}" } else { "Free" } } small { "{d.time} · {d.payment}" }
                    }
                }
            }
            if way.extra_kg > 0 { p { class: "muted", "{taka(way.charge)} up to 1 kg, + {taka(way.extra_kg)} per extra kg. We confirm the exact charge on the order call." } }
        }
        section { class: "block details", onmounted: move |e| details.set(Some(e.data())), h2 { if pickup { "2. Your contact details" } else { "2. Delivery address" } }
            if pickup {
                p { class: "muted", "Pick up from: " if way.address.is_empty() { {SHOP_ADDRESSES.join(" · ")} } else { "{way.address}" } }
            }
            if !pickup && !saved.is_empty() {
                div { class: "picks", role: "radiogroup", "aria-label": "Address",
                    for a in saved.clone() {
                        button { key: "{a.id}", role: "radio", "aria-checked": a.id == pick, class: if a.id == pick { "pick on" } else { "pick" },
                            onclick: move |_| picked.set(Some(a.id.clone())), b { "{a.name}" } span { "{a.phone}" } small { "{a.one_line()}" }
                        }
                    }
                    button { role: "radio", "aria-checked": use_new, class: if use_new { "pick on" } else { "pick" }, onclick: move |_| picked.set(Some(String::new())), b { "Use a new address" } }
                }
            }
            if pickup || use_new {
                Field { label: if pickup { "Your name" } else { "Receiver’s name" }, error: err("name"),
                    input { value: "{form.read().name}", autocomplete: "name", maxlength: 80, oninput: move |e| form.write().name = e.value() } }
                Field { label: "Mobile number", error: err("phone"),
                    input { r#type: "tel", value: "{form.read().phone}", placeholder: "01XXXXXXXXX", autocomplete: "tel", maxlength: 20, oninput: move |e| form.write().phone = e.value() } }
                if !pickup {
                    Field { label: "House, road and area", error: err("line"),
                        input { value: "{form.read().line}", autocomplete: "street-address", maxlength: 200, oninput: move |e| form.write().line = e.value() } }
                    Field { label: "Thana / Upazila (optional)", error: err("area"),
                        input { value: "{form.read().area}", maxlength: 60, oninput: move |e| form.write().area = e.value() } }
                    Field { label: "District", error: err("district"),
                        select { onchange: move |e| form.write().district = e.value(),
                            option { value: "", selected: form.read().district.is_empty(), "Choose a district" }
                            for d in DISTRICTS { option { value: d, selected: form.read().district == d, "{d}" } }
                        }
                    }
                }
            }
            if user.is_none() {
                Field { label: "Email (optional)", error: err("email"),
                    input { r#type: "email", value: "{email}", autocomplete: "email", maxlength: 120, oninput: move |e| email.set(e.value()) } }
                p { class: "muted", "With your email we send the order details and make an account, so you can follow or cancel the order." }
            }
            Field { label: "Note for us (optional)", textarea { rows: 2, maxlength: 500, value: "{note}", oninput: move |e| note.set(e.value()) } }
        }
        section { class: "block sums", h2 { "3. Your order" }
            for l in cart.available() {
                p { key: "{l.slug}|{l.variant:?}", span { "{l.qty} × {l.name}" if let Some(v) = &l.variant { " ({v})" } } b { "{taka(l.price * l.qty)}" } }
            }
            form { class: "coupon", onsubmit: move |e| { e.prevent_default(); apply(()) },
                input { value: "{code}", placeholder: "Coupon code", "aria-label": "Coupon code", autocapitalize: "characters", maxlength: 40, oninput: move |e| code.set(e.value()) }
                button { class: "btn line", r#type: "submit", "Apply" }
            }
            if !coupon_note().is_empty() { p { class: "muted", "{coupon_note}" } }
            hr {}
            p { span { "Subtotal" } b { "{taka(cart.subtotal())}" } }
            if discount > 0 { p { class: "off", span { "{discount_label}" } b { "−{taka(discount)}" } } }
            p { span { "Delivery" } b { if way.charge > 0 { "{taka(way.charge)}" } else { "Free" } } }
            p { class: "total", span { "Total" } b { "{taka(total)}" } }
            p { class: "muted", "Payment: {way.payment}. We call you to confirm before shipping." }
        }
        div { class: "buy-bar last", button { class: "btn", disabled: busy(), onclick: place, if busy() { "Placing your order…" } else { "Place order · {taka(total)}" } } }
    }
}

#[component]
pub fn Thanks() -> Element {
    let app = use_context::<App>();
    let Some(p) = app.placed.read().clone() else {
        return rsx! { Bar { title: "Order" } div { class: "empty", Link { to: Route::HomePage {}, class: "btn", "Go to home" } } };
    };
    let o = p.order;
    let items: String = o.items.iter().map(|i| format!("\n• {} × {}", i.name, i.qty)).collect();
    let message = format!("Hi PC PARADISE, I just placed order {} in the app:{items}\nTotal: {}", o.number(), taka(o.total));
    rsx! {
        div { class: "thanks",
            span { class: "tick", Icon { d: icon::CHECK, size: 40 } }
            h1 { "Thank you!" }
            p { "Your order " b { "{o.number()}" } " is placed. We call you on " b { "{o.address.phone}" } " to confirm it." }
            p { class: "total", span { "Total" } b { "{taka(o.total)}" } }
            if let Some(a) = p.account {
                div { class: "new-account",
                    if let Some(pass) = a.password {
                        b { "We made an account for you" }
                        p { "Mobile: " b { "{a.login}" } br {} "Password: " b { class: "pass", "{pass}" } }
                        small { "Write the password down now. It is shown only once." }
                    } else if a.linked {
                        p { "This mobile number already has an account. Sign in with it to see this order." }
                    }
                }
            }
            if app.user.read().is_some() { Link { to: Route::Orders {}, class: "btn wide", "See my orders" } }
            a { class: "btn line wide", href: whatsapp(&message), Icon { d: icon::CHAT } "Send it to us on WhatsApp" }
            Link { to: Route::HomePage {}, class: "btn line wide", "Continue shopping" }
        }
    }
}
