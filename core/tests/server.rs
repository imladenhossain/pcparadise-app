//! The app's core against a real copy of the shop's API. Runs only when TEST_SERVER is set, e.g.
//!   TEST_SERVER=http://127.0.0.1:5199 cargo test -p pcp-core --test server
//! It places orders, so it refuses anything but this PC.
use pcp_core::{api::*, cart::Cart, models::*, search::Query, settings::combo_discount, store::Store};
use std::time::{SystemTime, UNIX_EPOCH};

fn server() -> Option<String> {
    let s = std::env::var("TEST_SERVER").ok()?;
    assert!(s.starts_with("http://127.0.0.1:"), "only a test server on this PC");
    Some(s)
}
fn folder(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("pcp-app-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[tokio::test]
async fn shop_account_and_order() {
    let Some(url) = server() else { return };
    let dir = folder("shop");
    let api = Api::new(&url, Store::new(&dir));
    let unique = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() % 100_000_000;
    let phone = format!("017{unique:08}");

    // Shop
    let home = api.home().await.unwrap();
    assert!(!home.data.categories.is_empty() && !home.data.recommended.is_empty() && !home.saved);
    assert!(api.categories().await.unwrap().data.iter().all(|c| c.count > 0));
    let settings = api.settings().await;
    let list = api.products(&Query { category: "mice".into(), in_stock: true, ..Default::default() }).await.unwrap().data;
    assert!(list.total > 24 && list.items.len() == 24 && !list.facets.brands.is_empty());
    assert_eq!(api.product("no-such-product").await.unwrap_err().status, 404);

    // Wrong details give the server's message and fields
    let e = api.register("A", "bad", "123", "short").await.unwrap_err();
    assert_eq!(e.fields.len(), 4);
    assert_eq!(api.login(&phone, "wrong-password", "").await.unwrap_err().status, 401);

    // Sign up, and still signed in after the app is closed and opened again
    let user = api.register("Test Customer", &format!("t{unique}@example.com"), &phone, "test-password-1").await.unwrap().unwrap();
    assert_eq!(user.phone, phone);
    let again = Api::new(&url, Store::new(&dir));
    assert_eq!(again.me().await.unwrap().unwrap().id, user.id);

    // Cart, bundle discount, order: the server's total must be what the app showed
    let mouse = list.items.iter().find(|p| p.price >= 300).unwrap();
    let mouse = api.product(&mouse.slug).await.unwrap().data.product;
    let pads = api.products(&Query { category: "mouse-pads".into(), in_stock: true, ..Default::default() }).await.unwrap().data.items;
    let pad = pads.iter().find(|p| p.price >= 300).unwrap();
    let mut cart = Cart::default();
    let option = |p: &Product| p.has_options().then(|| p.variants.iter().find(|v| v.in_stock != Some(false)).unwrap().name.clone());
    cart.add(&mouse, option(&mouse).as_deref(), 2);
    cart.add(pad, option(pad).as_deref(), 1);
    let combo = combo_discount(cart.combo_lines(), &settings.combo());
    let charge = settings.delivery().iter().find(|d| d.id == "steadfast").unwrap().charge;
    assert!(combo.amount > 0);
    assert!(api.check_coupon("NOPE", &phone, &cart).await.unwrap_err().fields.contains_key("coupon"));
    let address = Address { name: "Test Customer".into(), phone: phone.clone(), line: "House 1, Road 2".into(), district: "Dhaka".into(), ..Default::default() };
    let order = NewOrder { zone: "steadfast".into(), address, save_address: true, ..Default::default() };
    let placed = again.place_order(&order, &cart).await.unwrap();
    assert_eq!((placed.order.subtotal, placed.order.discount, placed.order.total), (cart.subtotal(), combo.amount, cart.subtotal() + charge - combo.amount));
    assert_eq!(placed.user.unwrap().addresses.len(), 1);

    // My orders, tracking, cancel
    let orders = again.orders().await.unwrap();
    assert_eq!((orders.len(), orders[0].status(), orders[0].can_cancel()), (1, "Requested", true));
    assert_eq!(api.track(&placed.order.number(), &phone).await.unwrap().id, placed.order.id);

    // The background check: only what is new, once, and kept for the list in the app
    const NOON: u64 = 1_798_005_600; // 2026-12-23 12:00 in Bangladesh
    let number = placed.order.number();
    let status = async |to: &str| { reqwest::get(format!("{url}/test/status?phone={phone}&no={}&to={to}", &number[1..])).await.unwrap(); };
    let titles = |v: Vec<pcp_core::notices::Notice>| v.into_iter().filter(|n| n.order).map(|n| format!("{} {}", n.title, n.to)).collect::<Vec<_>>();
    assert!(titles(again.background_news(NOON).await).is_empty(), "an order seen for the first time is no news");
    status("Packed").await;
    let night = NOON + 15 * 3600;
    assert_eq!(titles(again.background_news(night).await), [format!("Order {number}: Packed /orders")], "orders also at night, every time while one is on its way");
    assert!(again.background_news(night + 900).await.is_empty(), "only once");
    assert_eq!(again.store().get::<pcp_core::notices::Notices>("notices").unwrap().list[0].title, format!("Order {number}: Packed"));
    status("Requested").await;

    // Without an account: followed by number and mobile number
    let guest = Api::new(&url, Store::new(dir.join("guest")));
    let mut n = pcp_core::notices::Notices::default();
    n.follow(number.clone(), phone.clone());
    n.orders(&[placed.order.clone()], NOON, true, true);
    guest.store().set("notices", &n);
    status("Shipped").await;
    assert_eq!(titles(guest.background_news(night).await), [format!("Order {number}: Shipped /track")]);
    status("Requested").await;

    // Shop news: at every look, at any hour. Cheaper products: in the daytime
    let quiet = Api::new(&url, Store::new(dir.join("quiet")));
    quiet.sync_catalog().await.unwrap();
    let mut old = quiet.catalog().to_vec();
    old.iter_mut().find(|p| p.slug == mouse.slug).unwrap().price += 100;
    quiet.store().set("catalog", &old);
    quiet.store().set("wishlist", &[&mouse.slug]);
    let quiet = Api::new(&url, Store::new(dir.join("quiet")));
    reqwest::get(format!("{url}/test/news?text=Big%20sale%20{unique}")).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_secs(11)).await; // the server keeps its settings for ten seconds
    let titles = |v: Vec<pcp_core::notices::Notice>| v.into_iter().map(|n| n.title).collect::<Vec<_>>();
    assert_eq!(titles(quiet.background_news(NOON - 10 * 3600).await), ["News from PC PARADISE"], "at night only the shop's own news");
    assert_eq!(titles(quiet.background_news(NOON).await), ["Price drop"], "the same news only once");
    reqwest::get(format!("{url}/test/news?text=Other%20news%20{unique}")).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_secs(11)).await;
    assert_eq!(titles(quiet.background_news(NOON + 900).await), ["News from PC PARADISE"], "new shop news at the next look, not an hour later");
    again.cancel(&placed.order.id, "Ordered by mistake").await.unwrap();
    assert_eq!(again.orders().await.unwrap()[0].status(), "Cancelled");

    // Lists, sign out, sign in
    assert_eq!(again.save_wishlist(&[mouse.slug.clone()]).await.unwrap().unwrap().wishlist, [mouse.slug]);
    again.logout().await;
    assert!(again.me().await.unwrap().is_none());
    assert_eq!(again.login(&phone, "test-password-1", "").await.unwrap().unwrap().id, user.id);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_guest_order_makes_an_account_and_signs_in() {
    let Some(url) = server() else { return };
    let dir = folder("guest");
    let api = Api::new(&url, Store::new(&dir));
    let unique = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() % 100_000_000;
    let p = api.products(&Query { category: "mouse-pads".into(), in_stock: true, ..Default::default() }).await.unwrap().data.items.remove(0);
    let mut cart = Cart::default();
    cart.add(&p, None, 1);
    let address = Address { name: "Guest".into(), phone: format!("018{unique:08}"), ..Default::default() };
    let o = NewOrder { zone: "pickup".into(), address, email: format!("g{unique}@example.com"), ..Default::default() };
    let placed = api.place_order(&o, &cart).await.unwrap();
    let account = placed.account.unwrap();
    assert!(account.created && account.password.is_some());
    assert_eq!(api.orders().await.unwrap().len(), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn without_internet_saved_pages_and_search_still_work() {
    let Some(url) = server() else { return };
    let dir = folder("offline");
    let api = Api::new(&url, Store::new(&dir));
    let n = api.sync_catalog().await.unwrap();
    assert!(n > 700, "{n}");
    let home = api.home().await.unwrap();
    let q = Query { q: "wireless mouse".into(), sort: "price-asc".into(), ..Default::default() };
    let online = api.products(&q).await.unwrap();

    let off = Api::new("http://127.0.0.1:9", Store::new(&dir));
    assert_eq!(off.home().await.unwrap(), Page { data: home.data, saved: true });
    let offline = off.products(&q).await.unwrap();
    assert!(offline.saved);
    assert_eq!(offline.data.total, online.data.total);
    let prices = |r: &Results| r.items.iter().map(|p| p.price).collect::<Vec<_>>();
    assert_eq!(prices(&offline.data), prices(&online.data));
    let e = off.product("not-opened-before").await.unwrap_err();
    assert_eq!(e.status, 0);
    let _ = std::fs::remove_dir_all(dir);
}
