//! Home, categories, search, product lists and the product page.
use crate::{App, Route, Seen, api, replace, ui::*};
use dioxus::prelude::*;
use pcp_core::{checks::taka, models::*, search::{self, Query}, text::{clean_html, spec_label}};

#[component]
pub fn HomePage() -> Element {
    let app = use_context::<App>();
    let mut home = app.home;
    let mut page = use_resource(move || async move {
        let r = api().home().await;
        if let Ok(p) = &r {
            home.set(Some(p.clone()));
        }
        r
    });
    let list = |sale: bool| Route::List { q: String::new(), category: String::new(), brand: String::new(), sale };
    let name = app.user.read().as_ref().and_then(|u| u.name.split_whitespace().next().map(String::from));
    let mine = app.user.read().is_some();
    let waiting = app.notices.read().waiting();
    let saved = app.wish.read().len();
    let top = home().and_then(|p| p.data.deals.into_iter().find(|p| p.saving() > 0 && p.in_stock));
    rsx! {
        header { class: "home-top",
            div { class: "home-row",
                img { class: "logo", src: asset!("/assets/logo-dark.png"), alt: "PC PARADISE" }
                Bell {}
            }
            if let Some(name) = name { h1 { class: "hello", "Hi, {name}!" } }
            Link { to: Route::Search {}, class: "search-link", Icon { d: icon::SEARCH, size: 20 } "Search products" }
        }
        div { class: "duo",
            Link { to: if mine { Route::Orders {} } else { Route::Track {} }, class: "dark",
                b { if mine { "My orders" } else { "Track an order" } }
                small { if waiting { "You have an order in progress" } else { "See where your order is" } }
                Icon { d: icon::TRUCK, size: 30 }
            }
            Link { to: Route::Wishlist {},
                b { "My list" }
                small { if saved == 0 { "Save products for later" } else if saved == 1 { "1 saved product" } else { "{saved} saved products" } }
                Icon { d: icon::HEART, size: 28 }
            }
        }
        if let Some(p) = home() {
            if p.saved { SavedNote {} }
            section { class: "plain",
                div { class: "block-head", h2 { "Shop by category" } Link { to: Route::Categories {}, "See all" } }
                div { class: "cats",
                    for c in p.data.categories.iter().take(8) { CategoryTile { key: "{c.slug}", category: c.clone() } }
                }
            }
            // The first deal gets the big card, the others follow in the row.
            if let Some(d) = &top {
                Link { class: "block offer", to: Route::ProductScreen { slug: d.slug.clone() },
                    Picture { src: d.images.first().cloned(), alt: d.name.clone() }
                    span { class: "save", "Save {taka(d.saving())}" }
                    h3 { "{d.name}" }
                    p { Price { price: d.price, regular: d.regular_price } }
                    span { class: "btn wide", "See the deal" }
                }
            }
            Row { title: "Today’s best deals", products: p.data.deals.iter().filter(|p| p.saving() > 0 && top.as_ref().is_none_or(|t| t.slug != p.slug)).cloned().collect::<Vec<_>>(), more: list(true) }
            section { class: "block help",
                div {
                    h2 { "Need help choosing?" }
                    p { "Ask us about any product, stock or delivery." }
                    div { class: "chips",
                        a { class: "btn", href: whatsapp("Hi PC PARADISE, I have a question."), "WhatsApp" }
                        button { class: "btn", onclick: move |_| crate::phone::call(&format!("+{}", pcp_core::settings::WHATSAPP_INTL)), "Call" }
                    }
                }
                Icon { d: icon::CHAT, size: 78 }
            }
            Row { title: "Recommended for you", products: p.data.recommended.clone(), more: list(false) }
            if !p.data.brands.is_empty() {
                section { class: "plain",
                    div { class: "block-head", h2 { "Shop by brand" } }
                    div { class: "chips",
                        for b in p.data.brands.iter() {
                            Link { key: "{b}", class: "chip", to: Route::List { q: String::new(), category: String::new(), brand: b.clone(), sale: false }, "{b}" }
                        }
                    }
                }
            }
        } else if let Some(Err(e)) = page() {
            Problem { error: e, retry: move |_| page.restart() }
        } else {
            Loading {}
        }
    }
}

#[component]
fn CategoryTile(category: Category) -> Element {
    rsx! {
        Link { to: Route::category(&category.slug), class: "cat",
            Picture { src: category.image.clone(), alt: "" }
            span { "{category.name}" }
        }
    }
}

#[component]
pub fn Categories() -> Element {
    let mut page = use_resource(|| async { api().categories().await });
    rsx! {
        Bar { title: "Categories" }
        match page() {
            None => rsx! { Loading {} },
            Some(Err(e)) => rsx! { Problem { error: e, retry: move |_| page.restart() } },
            Some(Ok(p)) => rsx! {
                if p.saved { SavedNote {} }
                div { class: "cat-tiles",
                    for c in p.data {
                        Link { key: "{c.slug}", to: Route::category(&c.slug),
                            Picture { src: c.image.clone(), alt: "" }
                            b { "{c.name}" }
                            small { if c.count == 1 { "1 product" } else { "{c.count} products" } }
                        }
                    }
                }
            },
        }
    }
}

#[component]
pub fn Search() -> Element {
    let app = use_context::<App>();
    let mut text = use_signal(String::new);
    // Answers come from the catalog on the phone, so they appear while typing.
    let found = use_memo(move || search::suggest(&api().catalog(), &text(), 8));
    let go = move || {
        let q = text().trim().to_string();
        if !q.is_empty() {
            navigator().push(Route::List { q, category: String::new(), brand: String::new(), sale: false });
        }
    };
    rsx! {
        form { class: "bar find", onsubmit: move |e| { e.prevent_default(); go() },
            button { r#type: "button", class: "bar-btn", "aria-label": "Back", onclick: move |_| crate::phone::go_back(app), Icon { d: icon::BACK, size: 24 } }
            input {
                class: "search-box", r#type: "search", enterkeyhint: "search", placeholder: "Search products", "aria-label": "Search products", maxlength: 80,
                value: "{text}",
                oninput: move |e| text.set(e.value()),
                onmounted: move |e| async move { let _ = e.set_focus(true).await; },
            }
            button { r#type: "submit", class: "bar-btn", "aria-label": "Search", Icon { d: icon::SEARCH, size: 22 } }
        }
        div { class: "found",
            for p in found() {
                Link { key: "{p.slug}", to: Route::ProductScreen { slug: p.slug.clone() },
                    Picture { src: p.images.first().cloned(), alt: "" }
                    span { b { "{p.name}" } small { "{taka(p.price)}" if !p.in_stock { " · Out of stock" } } }
                }
            }
            if text().trim().chars().count() >= 2 {
                button { class: "found-all", onclick: move |_| go(), Icon { d: icon::SEARCH, size: 18 } "See all results for “{text().trim()}”" }
            }
        }
    }
}

const SORTS: [(&str, &str); 5] =
    [("popular", "Popular"), ("price-asc", "Price: low to high"), ("price-desc", "Price: high to low"), ("discount", "Biggest saving"), ("newest", "Newest")];

#[component]
pub fn List(q: String, category: String, brand: String, sale: bool) -> Element {
    let mut app = use_context::<App>();
    let start = use_hook(|| Query { q: q.clone(), category: category.clone(), brand: brand.clone(), on_sale: sale, sort: "popular".into(), page: 1, ..Default::default() });
    let mut seen = use_signal(|| app.seen.peek().clone().filter(|s| s.start == start));
    let mut now = use_signal(|| seen.peek().as_ref().map_or(start.clone(), |s| s.now.clone()));
    let mut problem = use_signal(|| None);
    let mut busy = use_signal(|| false);
    let mut filters = app.sheet;
    use_drop(move || filters.set(false));

    let first = CopyValue::new(start.clone());
    // Page 1 starts a new list, later pages are added to it. An answer that comes after the customer changed the filters is dropped.
    let load = use_callback(move |next: Query| {
        now.set(next.clone());
        problem.set(None);
        busy.set(true);
        spawn(async move {
            let r = api().products(&next).await;
            if *now.peek() != next {
                return;
            }
            busy.set(false);
            match r {
                Ok(p) => {
                    let mut items = if next.page > 1 { seen.peek().as_ref().map(|s| s.items.clone()).unwrap_or_default() } else { vec![] };
                    let mut info = p.data;
                    items.append(&mut info.items);
                    let s = Seen { start: first.peek().clone(), now: next, items, info, saved: p.saved };
                    app.seen.set(Some(s.clone()));
                    seen.set(Some(s));
                }
                Err(e) => problem.set(Some(e)),
            }
        });
    });
    use_hook(|| {
        if seen.peek().is_none() {
            load.call(start.clone());
        }
    });
    let change = move |f: &dyn Fn(&mut Query)| {
        let mut n = now.peek().clone();
        f(&mut n);
        n.page = 1;
        load.call(n);
    };

    let name = seen().and_then(|s| s.info.facets.categories.iter().find(|c| c.value == category).and_then(|c| c.label.clone()));
    let title = match (&q, &category, &brand, sale) {
        (q, ..) if !q.is_empty() => format!("“{q}”"),
        (_, c, ..) if !c.is_empty() => name.unwrap_or_else(|| c.replace('-', " ")),
        (_, _, b, _) if !b.is_empty() => b.clone(),
        (.., true) => "Offers".into(),
        _ => "All products".into(),
    };
    // Hop to another category without filling up the way back. The chosen one stands first, so it is always in view.
    let mut others = use_resource(move || async move {
        let home = app.home.peek().as_ref().map(|p| p.data.categories.clone()).unwrap_or_default();
        if home.is_empty() { api().categories().await.map(|p| p.data).unwrap_or_default() } else { home }
    })()
    .unwrap_or_default();
    others.sort_by_key(|c| c.slug != category);
    let jump = q.is_empty() && brand.is_empty();
    let hop = move |category: String, sale: bool| replace(app, Route::List { q: String::new(), category, brand: String::new(), sale });
    let n = now();
    let active = (n.brand != brand) as usize + n.specs.len() + n.in_stock as usize + (n.on_sale != sale) as usize;
    rsx! {
        Bar { title }
        div { class: "strip",
            button { class: "chip round", "aria-label": "Filter", onclick: move |_| filters.set(true), Icon { d: icon::FILTER, size: 20 } if active > 0 { em { "{active}" } } }
            if jump {
                button { class: if category.is_empty() && !sale { "chip on" } else { "chip" }, onclick: move |_| hop(String::new(), false), "All" }
                button { class: if category.is_empty() && sale { "chip on" } else { "chip" }, onclick: move |_| hop(String::new(), true), "Offers" }
                for c in others {
                    button { key: "{c.slug}", class: if c.slug == category { "chip on" } else { "chip" }, onclick: move |_| hop(c.slug.clone(), false), "{c.name}" }
                }
            }
        }
        div { class: "list-tools",
            span { if let Some(s) = seen() { if s.info.total == 1 { "1 product" } else { "{s.info.total} products" } } }
            select { "aria-label": "Sort by", onchange: move |e| change(&|q| q.sort = e.value()),
                for (id, label) in SORTS { option { value: id, selected: n.sort == id, "{label}" } }
            }
        }
        if let Some(e) = problem() {
            Problem { error: e, retry: move |_| load.call(now()) }
        } else if let Some(s) = seen() {
            if s.saved { SavedNote {} }
            if s.items.is_empty() {
                div { class: "empty", p { "No products match. Try fewer filters or another word." } }
            }
            div { class: if busy() && n.page == 1 { "grid dim" } else { "grid" },
                for p in s.items { Card { key: "{p.slug}", product: p } }
            }
            if s.info.page < s.info.pages {
                button { class: "btn line wide", disabled: busy(), onclick: move |_| { let mut n = now(); n.page += 1; load.call(n) },
                    if busy() { "Loading…" } else { "Show more" }
                }
            }
        } else {
            Loading {}
        }
        if filters() {
            Filters { query: n, facets: seen().map(|s| s.info.facets).unwrap_or_default(), total: seen().map_or(0, |s| s.info.total),
                on_change: move |q: Query| change(&|n| *n = q.clone()), on_close: move |_| filters.set(false) }
        }
    }
}

#[component]
fn Filters(query: Query, facets: Facets, total: i64, on_change: EventHandler<Query>, on_close: EventHandler) -> Element {
    let q = use_signal(|| query.clone());
    let mut q = q;
    if *q.peek() != query {
        q.set(query);
    }
    let change = move |f: &dyn Fn(&mut Query)| {
        let mut n = q.peek().clone();
        f(&mut n);
        on_change.call(n);
    };
    let n = q();
    rsx! {
        div { class: "shade", onclick: move |_| on_close.call(()) }
        div { class: "sheet", role: "dialog", "aria-label": "Filter",
            Edges {}
            div { class: "sheet-head", h2 { "Filter" }
                button { class: "link", onclick: move |_| change(&|q| { q.brand.clear(); q.specs.clear(); q.in_stock = false; q.on_sale = false }), "Clear" }
            }
            div { class: "sheet-body",
                div { class: "chips",
                    button { class: if n.in_stock { "chip on" } else { "chip" }, "aria-pressed": n.in_stock, onclick: move |_| change(&|q| q.in_stock = !q.in_stock), "In stock" }
                    button { class: if n.on_sale { "chip on" } else { "chip" }, "aria-pressed": n.on_sale, onclick: move |_| change(&|q| q.on_sale = !q.on_sale), "On sale" }
                }
                if facets.brands.len() > 1 {
                    h3 { "Brand" }
                    div { class: "chips",
                        for b in facets.brands {
                            button { key: "{b.value}", class: if n.brand == b.value { "chip on" } else { "chip" }, "aria-pressed": n.brand == b.value,
                                onclick: move |_| change(&|q| q.brand = if q.brand == b.value { String::new() } else { b.value.clone() }), "{b.value}" small { "{b.count}" }
                            }
                        }
                    }
                }
                for f in facets.specs {
                    div { key: "{f.key}",
                        h3 { "{f.label}" }
                        div { class: "chips",
                            for (v, key) in f.values.into_iter().map(|v| (v, f.key.clone())) {
                                {
                                    let pair = (key, v.value.clone());
                                    let on = n.specs.contains(&pair);
                                    rsx! {
                                        button { key: "{v.value}", class: if on { "chip on" } else { "chip" }, "aria-pressed": on,
                                            onclick: move |_| change(&|q| if on { q.specs.retain(|s| *s != pair) } else { q.specs.push(pair.clone()) }),
                                            "{v.value}" small { "{v.count}" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            button { class: "btn wide", onclick: move |_| on_close.call(()), if total == 1 { "Show 1 product" } else { "Show {total} products" } }
        }
    }
}

#[component]
pub fn ProductScreen(slug: String) -> Element {
    let id = slug.clone();
    let mut page = use_resource(move || {
        let slug = id.clone();
        async move { api().product(&slug).await }
    });
    match page() {
        None => rsx! { Bar { title: "" } Loading {} },
        Some(Err(e)) => rsx! { Bar { title: "Product" } Problem { error: e, retry: move |_| page.restart() } },
        Some(Ok(p)) => rsx! { ProductView { page: p.data, saved: p.saved } },
    }
}

#[component]
fn ProductView(page: ProductPage, saved: bool) -> Element {
    let app = use_context::<App>();
    let p = use_hook(|| CopyValue::new(page.product.clone()));
    let mut picked = use_signal(|| None::<String>);
    let mut ask = use_signal(|| false);
    let mut shown = use_signal(|| 0usize);
    let product = p.read().clone();
    let sold = product.with_variant(picked().as_deref());
    let options = product.has_options();

    // The chosen option's own picture first, then the others.
    let first = picked().and_then(|n| product.variant(&n)?.image.clone());
    let mut pictures: Vec<String> = first.into_iter().chain(product.images.iter().cloned()).collect();
    let mut known = std::collections::HashSet::new();
    pictures.retain(|x| known.insert(x.clone()));

    // An option must be chosen before the product goes in the cart.
    let add = move |now: bool| {
        if options && picked.peek().is_none() {
            ask.set(true);
            app.say("Choose an option first");
            return;
        }
        app.change_cart(|c| c.add(&p.read(), picked.peek().as_deref(), 1));
        if now {
            navigator().push(Route::Checkout {});
        } else {
            app.say("Added to cart");
        }
    };
    let slug = product.slug.clone();
    // Already in the cart: the button becomes a counter.
    let line = app.cart.read().lines.iter().position(|l| l.slug == slug && l.variant == picked()).map(|i| (i, app.cart.read().lines[i].qty));
    let option_name = product.option_name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| "Option".into());
    let message = format!(
        "Hi PC PARADISE, I want to order:\n{}{}\nSKU {} · {}",
        product.name, picked().map(|v| format!(" – {v}")).unwrap_or_default(), product.sku, taka(sold.price)
    );
    let overview = clean_html(&product.description_html);
    let first_key = pictures.first().cloned().unwrap_or_default();
    rsx! {
        div { class: "float",
            button { class: "bar-btn", "aria-label": "Back", onclick: move |_| crate::phone::go_back(app), Icon { d: icon::BACK, size: 22 } }
            Heart { slug: slug.clone(), class: "bar-btn" }
        }
        if saved { SavedNote {} }
        // A new key when the option changes: the gallery starts at its picture.
        div { class: "photos",
            for k in [first_key] {
                div { key: "{k}", class: "gallery",
                    onscroll: move |e| {
                        let at = (e.scroll_left() / f64::from(e.client_width().max(1))).round() as usize;
                        if *shown.peek() != at { shown.set(at) }
                    },
                    if pictures.is_empty() { Picture { src: None, alt: product.name.clone() } }
                    for src in pictures.iter() { Picture { key: "{src}", src: src.clone(), alt: product.name.clone() } }
                }
            }
            if pictures.len() > 1 {
                div { class: "dots", role: "img", "aria-label": "Picture {shown() + 1} of {pictures.len()}",
                    for i in 0..pictures.len() { i { class: if i == shown() { "on" } else { "" } } }
                }
            }
        }
        section { class: "block pd",
            h1 { "{product.name}" }
            div { class: "pd-price", Price { price: sold.price, regular: sold.regular_price } if sold.saving() > 0 { span { class: "save-text", "Save {taka(sold.saving())}" } } }
            ul { class: "facts",
                if !product.brand.is_empty() { li { b { "{product.brand}" } small { "Brand" } } }
                li { b { class: if sold.in_stock { "in" } else { "no" }, if sold.in_stock { "In stock" } else { "Out of stock" } } small { "Stock" } }
                if !product.warranty.is_empty() || product.no_warranty { li { b { if product.warranty.is_empty() { "None" } else { "{product.warranty}" } } small { "Warranty" } } }
            }
            if options {
                div { class: if ask() && picked().is_none() { "options ask" } else { "options" }, role: "radiogroup", "aria-label": "{option_name}",
                    p { b { "{option_name}" } if let Some(v) = picked() { ": {v}" } else { " – choose one" } }
                    div { class: "chips",
                        for v in product.variants.clone() {
                            button { key: "{v.name}", role: "radio", "aria-checked": picked().as_ref() == Some(&v.name), disabled: v.in_stock == Some(false),
                                class: if picked().as_ref() == Some(&v.name) { "chip opt on" } else { "chip opt" },
                                onclick: move |_| { picked.set(Some(v.name.clone())); shown.set(0) },
                                if v.image.is_some() { Picture { src: v.image.clone(), alt: "" } }
                                "{v.name}"
                            }
                        }
                    }
                }
            }
            div { class: "pd-more",
                a { href: whatsapp(&message), Icon { d: icon::CHAT } "Order on WhatsApp" }
                button { onclick: move |_| crate::phone::call(&format!("+{}", pcp_core::settings::WHATSAPP_INTL)), Icon { d: icon::PHONE } "Call" }
            }
        }
        section { class: "block",
            h2 { "Delivery" }
            ul { class: "ways",
                for d in app.settings.read().delivery() {
                    li { key: "{d.id}", b { "{d.label}" } span { if d.charge > 0 { "from {taka(d.charge)}" } else { "Free" } } small { "{d.time} · {d.payment}" } }
                }
            }
        }
        if !product.features.is_empty() {
            section { class: "block", h2 { "Key features" } ul { class: "features", for f in product.features.iter() { li { "{f}" } } } }
        }
        if !product.specs.is_empty() {
            section { class: "block", h2 { "Specifications" }
                table { class: "specs", tbody {
                    for (k, v) in product.specs.iter().filter(|(_, v)| !v.is_null() && v.as_str() != Some("")) {
                        tr { key: "{k}", th { "{spec_label(k)}" } td { if let Some(t) = v.as_str() { "{t}" } else { "{v}" } } }
                    }
                } }
            }
        }
        if !overview.is_empty() { section { class: "block", h2 { "Overview" } div { class: "text", dangerous_inner_html: "{overview}" } } }
        if !product.package_contents.is_empty() { section { class: "block", h2 { "In the box" } p { class: "lines", "{product.package_contents}" } } }
        Row { title: "Similar products", products: page.related.clone() }
        div { class: "buy-bar",
            if !sold.in_stock {
                button { class: "btn dark", disabled: true, "Out of stock" }
            } else if let Some((i, qty)) = line {
                div { class: "count",
                    button { "aria-label": "One less", onclick: move |_| app.change_cart(|c| if qty > 1 { c.set_qty(i, qty - 1) } else { c.remove(i) }), Icon { d: icon::MINUS } }
                    span { "{qty} in cart" }
                    button { "aria-label": "One more", disabled: qty >= pcp_core::cart::MAX_QTY, onclick: move |_| app.change_cart(|c| c.set_qty(i, qty + 1)), Icon { d: icon::PLUS } }
                }
                Link { to: Route::Checkout {}, class: "btn dark", "Checkout" }
            } else {
                button { class: "btn add", onclick: move |_| { let mut add = add; add(false) }, b { "{taka(sold.price)}" } "Add to cart" }
                button { class: "btn dark", onclick: move |_| { let mut add = add; add(true) }, "Buy now" }
            }
        }
    }
}
