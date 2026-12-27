//! Search in the copy of the catalog kept on the phone: instant suggestions, and lists without internet.
//! Same rules as the server (server/src/store/query.ts), so both give the same order.
use crate::{checks::url_encode, models::*};
use std::{cmp::Reverse, collections::BTreeMap};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Query {
    pub q: String,
    pub category: String,
    pub brand: String,
    pub sort: String,
    pub in_stock: bool,
    pub on_sale: bool,
    /// Specification filters: (key, value), e.g. ("interface", "Bluetooth"). Only with internet.
    pub specs: Vec<(String, String)>,
    pub page: i64,
}
pub const PAGE_SIZE: usize = 24;

impl Query {
    pub fn to_url(&self) -> String {
        let mut parts = vec![format!("page={}", self.page.max(1)), format!("limit={PAGE_SIZE}")];
        let mut add = |k: &str, v: &str| {
            if !v.is_empty() {
                parts.push(format!("{}={}", url_encode(k), url_encode(v)));
            }
        };
        add("q", self.q.trim());
        add("category", &self.category);
        add("brand", &self.brand);
        add("sort", &self.sort);
        add("inStock", if self.in_stock { "1" } else { "" });
        add("onSale", if self.on_sale { "1" } else { "" });
        let mut specs: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (k, v) in &self.specs {
            specs.entry(k).or_default().push(v);
        }
        for (k, v) in specs {
            add(&format!("s.{k}"), &v.join(","));
        }
        format!("/products?{}", parts.join("&"))
    }
}

fn hay(p: &Product) -> String {
    let mut s = format!("{} {} {} {} {}", p.name, p.category, p.brand, p.sku, p.features.join(" "));
    for v in p.specs.values() {
        s.push(' ');
        match v.as_str() {
            Some(t) => s.push_str(t),
            None => s.push_str(&v.to_string()),
        }
    }
    s.to_lowercase()
}
fn matches(p: &Product, words: &[String]) -> bool {
    words.is_empty() || { let h = hay(p); words.iter().all(|w| h.contains(w.as_str())) }
}
fn words(q: &str) -> Vec<String> {
    q.to_lowercase().split_whitespace().map(String::from).collect()
}
fn count<'a>(items: impl Iterator<Item = (&'a str, Option<&'a str>)>) -> Vec<FacetValue> {
    let mut n: BTreeMap<&str, FacetValue> = BTreeMap::new();
    for (value, label) in items.filter(|(v, _)| !v.is_empty()) {
        n.entry(value).or_insert_with(|| FacetValue { value: value.into(), label: label.map(Into::into), count: 0 }).count += 1;
    }
    n.into_values().collect()
}

pub fn search(all: &[Product], q: &Query) -> Results {
    let w = words(&q.q);
    let base: Vec<&Product> = all.iter().filter(|p| matches(p, &w)).collect();
    let in_cat: Vec<&Product> = base.iter().copied().filter(|p| q.category.is_empty() || p.category_slug == q.category).collect();
    let mut items: Vec<&Product> = in_cat
        .iter()
        .copied()
        .filter(|p| (q.brand.is_empty() || p.brand == q.brand) && (!q.in_stock || p.in_stock) && (!q.on_sale || p.saving() > 0))
        .collect();
    match q.sort.as_str() {
        "price-asc" => items.sort_by_key(|p| p.price),
        "price-desc" => items.sort_by_key(|p| Reverse(p.price)),
        "discount" => items.sort_by_key(|p| Reverse(p.saving())),
        _ => items.sort_by_key(|p| (Reverse(p.in_stock), Reverse(p.review_count.unwrap_or(0)), p.sort_order)),
    }
    let total = items.len();
    let pages = total.div_ceil(PAGE_SIZE).max(1);
    let page = (q.page.max(1) as usize).min(pages);
    let mut categories = count(base.iter().map(|p| (p.category_slug.as_str(), Some(p.category.as_str()))));
    categories.sort_by_key(|c| Reverse(c.count));
    Results {
        items: items.into_iter().skip((page - 1) * PAGE_SIZE).take(PAGE_SIZE).cloned().collect(),
        total: total as i64,
        page: page as i64,
        pages: pages as i64,
        facets: Facets { categories, brands: count(in_cat.iter().map(|p| (p.brand.as_str(), None))), specs: vec![] },
    }
}

/// While typing: the best few products. Names that contain the words come before products that only mention them.
pub fn suggest(all: &[Product], q: &str, limit: usize) -> Vec<Product> {
    let w = words(q);
    if q.trim().chars().count() < 2 {
        return vec![];
    }
    let mut found: Vec<&Product> = all.iter().filter(|p| matches(p, &w)).collect();
    found.sort_by_key(|p| {
        let name = p.name.to_lowercase();
        (!w.iter().all(|x| name.contains(x.as_str())), Reverse(p.in_stock), p.sort_order)
    });
    found.into_iter().take(limit).cloned().collect()
}
