use crate::{cart::Cart, checks::*, models::*, search::*, settings::*, store::Store};

fn product(slug: &str, category: &str, price: i64) -> Product {
    Product { slug: slug.into(), name: slug.replace('-', " "), category_slug: category.into(), category: category.into(), price, in_stock: true, ..Default::default() }
}

#[test]
fn money_has_bangladeshi_commas() {
    for (n, s) in [(0, "৳0"), (650, "৳650"), (1200, "৳1,200"), (45999, "৳45,999"), (123456, "৳1,23,456"), (12345678, "৳1,23,45,678"), (-50, "−৳50")] {
        assert_eq!(taka(n), s);
    }
}

#[test]
fn phone_and_email_checks_match_the_server() {
    for ok in ["01712345678", "+8801712345678", "8801912345678", "01330-008899", " 01512 345678 "] {
        assert!(phone_ok(ok), "{ok}");
    }
    for bad in ["", "0171234567", "01212345678", "017123456789", "1712345678", "০১৭১২৩৪৫৬৭৮"] {
        assert!(!phone_ok(bad), "{bad}");
    }
    assert!(email_ok("a@b.co") && !email_ok("a@b") && !email_ok("a b@c.com") && !email_ok("a@b@c.com") && !email_ok("@b.com"));
}

#[test]
fn address_needs_everything_except_for_pickup() {
    let a = Address { name: "Rahim".into(), phone: "01712345678".into(), ..Default::default() };
    assert_eq!(address_problems(&a, false).into_keys().collect::<Vec<_>>(), ["district", "line"]);
    assert!(address_problems(&a, true).is_empty());
}

#[test]
fn cart_keeps_options_apart_and_limits_quantity() {
    let v = |name: &str, price| Variant { name: name.into(), price: Some(price), in_stock: Some(true), ..Default::default() };
    let p = Product { variants: vec![v("Black", 650), v("White", 700)], ..product("mouse", "mice", 650) };
    let mut c = Cart::default();
    c.add(&p, Some("Black"), 1);
    c.add(&p, Some("White"), 2);
    c.add(&p, Some("Black"), 1);
    assert_eq!((c.lines.len(), c.count(), c.subtotal()), (2, 4, 650 * 2 + 700 * 2));
    c.add(&p, Some("Black"), 50);
    assert_eq!(c.lines[0].qty, 20);
    c.set_qty(0, 0);
    assert_eq!(c.lines[0].qty, 1);
}

#[test]
fn cart_takes_new_prices_and_drops_sold_out_from_the_total() {
    let mut c = Cart::default();
    c.add(&product("a", "mice", 500), None, 2);
    c.add(&product("b", "mice", 300), None, 1);
    assert!(!c.refresh("a", Some(&product("a", "mice", 500))));
    assert!(c.refresh("a", Some(&product("a", "mice", 550))));
    assert!(c.refresh("b", None));
    assert_eq!((c.subtotal(), c.lines.len()), (1100, 2));
}

#[test]
fn bundle_discount_is_the_same_sum_as_the_website() {
    let mut c = Cart::default();
    let r = ComboRules::default();
    c.add(&product("k", "keyboards", 2000), None, 1);
    assert_eq!(combo_discount(c.combo_lines(), &r).next, Some((1, 3.0)));
    c.add(&product("m", "mice", 999), None, 1);
    let d = combo_discount(c.combo_lines(), &r);
    assert_eq!((d.amount, d.label.as_str()), (89, "Bundle discount (2 accessories, 3%)")); // 2999 × 3% = 89.97
    c.add(&product("m2", "mice", 1000), None, 1); // a second mouse adds to the amount, not to the count
    assert_eq!(combo_discount(c.combo_lines(), &r).amount, 119);
    c.add(&product("pad", "mouse-pads", 200), None, 1); // under ৳300: does not count
    assert_eq!(combo_discount(c.combo_lines(), &r).amount, 119);
    assert_eq!(combo_discount(c.combo_lines(), &ComboRules { max_discount: 100, ..r }).amount, 100);
}

#[test]
fn delivery_uses_the_shops_changes() {
    assert_eq!(Settings::default().delivery().iter().map(|d| d.charge).collect::<Vec<_>>(), [120, 20, 0]);
    let s: Settings = serde_json::from_str(r#"{"delivery":[{"id":"steadfast","charge":130},{"id":"speedpost","on":false}],"other":1}"#).unwrap();
    assert_eq!(s.delivery().iter().map(|d| (d.id.as_str(), d.charge)).collect::<Vec<_>>(), [("steadfast", 130), ("pickup", 0)]);
}

#[test]
fn odd_product_data_still_opens() {
    let p: Product = serde_json::from_str(r#"{"slug":"x","name":"X","price":99.6,"regularPrice":null,"images":null,"specs":{"dpi":1200},"warranty":null,"new":true}"#).unwrap();
    assert_eq!((p.price, p.saving(), p.images.len()), (100, 0, 0));
}

#[test]
fn search_finds_words_in_any_order_and_filters() {
    let mut a = product("rk-royal-kludge-r65", "keyboards", 5000);
    a.brand = "Royal Kludge".into();
    a.specs.insert("interface".into(), "Bluetooth".into());
    let mut b = product("fantech-mouse", "mice", 900);
    b.regular_price = Some(1200);
    let all = [a, b];
    let find = |q: Query| search(&all, &q).items.into_iter().map(|p| p.slug).collect::<Vec<_>>();
    assert_eq!(find(Query { q: "bluetooth r65".into(), ..Default::default() }), ["rk-royal-kludge-r65"]);
    assert_eq!(find(Query { on_sale: true, ..Default::default() }), ["fantech-mouse"]);
    assert_eq!(find(Query { sort: "price-asc".into(), ..Default::default() }), ["fantech-mouse", "rk-royal-kludge-r65"]);
    assert_eq!(suggest(&all, "fan", 5).len(), 1);
    assert!(suggest(&all, "f", 5).is_empty());
    let q = Query { q: "a&b".into(), specs: vec![("interface".into(), "Wired".into()), ("interface".into(), "Bluetooth".into())], ..Default::default() };
    assert_eq!(q.to_url(), "/products?page=1&limit=24&q=a%26b&s.interface=Wired%2CBluetooth");
}

#[test]
fn store_keeps_long_keys_apart() {
    let s = Store::new(std::env::temp_dir().join(format!("pcp-core-test-{}", std::process::id())));
    let long = "/products/".to_string() + &"x".repeat(90);
    s.set(&(long.clone() + "1"), &1);
    s.set(&(long.clone() + "2"), &2);
    assert_eq!((s.get::<i32>(&(long.clone() + "1")), s.get::<i32>(&(long.clone() + "2"))), (Some(1), Some(2)));
    s.remove(&(long.clone() + "1"));
    assert_eq!(s.get::<i32>(&(long + "1")), None);
}

#[test]
fn product_text_keeps_formatting_but_nothing_that_runs() {
    use crate::text::*;
    let h = clean_html(r#"<p class="x" onclick="bad()">Fast <STRONG>mouse</STRONG><br/></p><script>bad("<p>")</script><img src=x onerror=bad()><a href="https://x">site</a><!-- <b> -->"#);
    assert_eq!(h, "<p>Fast <strong>mouse</strong><br></p>site");
    assert_eq!(clean_html("a < b <img src=x onerror=bad() "), "a &lt; b &lt;img src=x onerror=bad() ");
    assert_eq!((spec_label("maxDpi"), spec_label("batteryLife")), ("Max DPI".into(), "Battery Life".into()));
}

#[test]
fn notifications_tell_only_real_news_and_only_once() {
    use crate::{models::{Order, Product}, notices::*};
    assert_eq!(seconds("1970-01-02T00:00:01.000Z"), Some(86_401));
    assert_eq!(seconds("2026-12-23T14:43:28.000Z"), Some(1_798_037_008));
    assert_eq!((seconds("bad"), seconds("2026-99-01")), (None, None));
    assert_eq!((ago(0, 59), ago(0, 60), ago(0, 7200), ago(90, 0)), ("Just now".into(), "1 minute ago".into(), "2 hours ago".into(), "Just now".into()));

    let order = |status: &str| Order { id: "xxabc123".into(), status: Some(status.into()), ..Default::default() };
    let mut n = Notices::default();
    assert_eq!(n.orders(&[order("Delivered")], 10, false, false), 0, "an old order of an account is not news");
    let mut n = Notices::default();
    assert_eq!(n.orders(&[order("Requested")], 10, true, true), 1);
    assert_eq!((n.orders(&[order("Requested")], 20, false, false), n.unread()), (0, 0));
    assert_eq!((n.orders(&[order("Shipped")], 30, false, false), n.unread()), (1, 1));
    assert_eq!((n.list[0].title.as_str(), n.list[0].to.as_str()), ("Order #ABC123: Shipped", "/orders"));

    assert_eq!((n.announcement("Eid offer", "/", 40), n.announcement("Eid offer", "/", 50), n.announcement("", "/", 60)), (1, 0, 0));

    let p = |price, in_stock| vec![Product { slug: "m1".into(), name: "Mouse".into(), price, in_stock, ..Default::default() }];
    let mine = ["m1".to_string()];
    assert_eq!(n.my_list(&mine, &p(500, true), &p(450, true), 70), 1);
    assert_eq!(n.list[0].text, "Mouse is now ৳450 (was ৳500).");
    assert_eq!(n.my_list(&mine, &p(450, true), &p(500, true), 80) + n.my_list(&mine, &p(500, true), &p(400, false), 81) + n.my_list(&[], &p(500, true), &p(1, true), 82), 0);
    assert_eq!((n.my_list(&mine, &p(400, false), &p(400, true), 90), n.list[0].title.as_str()), (1, "Back in stock"));

    n.signed_out();
    assert!(n.list.len() == 3 && n.list.iter().all(|x| !x.order), "order news leaves with the account");
    n.follow("#ABC123".into(), "017".into());
    n.orders(&[order("Requested")], 100, true, true);
    assert_eq!(n.next_check(), Some(300), "an order is on its way");
    n.orders(&[order("Delivered")], 110, false, false);
    assert!(n.followed.is_empty() && n.list[0].to == "/track", "a finished guest order is no longer followed");
    assert_eq!(n.next_check(), None, "nothing to wait for");
}
