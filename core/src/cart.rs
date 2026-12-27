//! The cart: kept on the phone. Prices are only shown here; the server takes its own prices for every order.
use crate::{models::Product, settings::ComboLine};
use serde::{Deserialize, Serialize};

pub const MAX_QTY: i64 = 20;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    pub slug: String,
    pub variant: Option<String>,
    pub name: String,
    pub image: Option<String>,
    pub category: String,
    pub price: i64,
    pub regular_price: Option<i64>,
    pub in_stock: bool,
    pub qty: i64,
}
impl Line {
    fn new(p: &Product, variant: Option<&str>, qty: i64) -> Line {
        let v = variant.and_then(|n| p.variant(n));
        let sold = p.with_variant(variant);
        Line {
            slug: p.slug.clone(),
            variant: v.map(|v| v.name.clone()),
            name: p.name.clone(),
            image: v.and_then(|v| v.image.clone()).or_else(|| p.images.first().cloned()),
            category: p.category_slug.clone(),
            price: sold.price,
            regular_price: sold.regular_price,
            in_stock: sold.in_stock,
            qty: qty.clamp(1, MAX_QTY),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Cart {
    pub lines: Vec<Line>,
}

impl Cart {
    /// Each product + option is its own line; adding it again raises the quantity.
    pub fn add(&mut self, p: &Product, variant: Option<&str>, qty: i64) {
        let new = Line::new(p, variant, qty);
        match self.lines.iter_mut().find(|l| l.slug == new.slug && l.variant == new.variant) {
            Some(l) => *l = Line { qty: (l.qty + qty).clamp(1, MAX_QTY), ..new },
            None => self.lines.push(new),
        }
    }
    pub fn set_qty(&mut self, at: usize, qty: i64) {
        if let Some(l) = self.lines.get_mut(at) {
            l.qty = qty.clamp(1, MAX_QTY);
        }
    }
    pub fn remove(&mut self, at: usize) {
        if at < self.lines.len() {
            self.lines.remove(at);
        }
    }
    /// Today's price and stock from the server. None = the product is no longer sold. Returns true when a price or stock changed.
    pub fn refresh(&mut self, slug: &str, now: Option<&Product>) -> bool {
        let mut changed = false;
        for l in self.lines.iter_mut().filter(|l| l.slug == slug) {
            let gone = |l: &Line| Line { in_stock: false, ..l.clone() };
            let new = match now {
                Some(p) if l.variant.as_deref().is_none_or(|v| p.variant(v).is_some()) => Line::new(p, l.variant.as_deref(), l.qty),
                _ => gone(l),
            };
            changed |= new.price != l.price || new.in_stock != l.in_stock;
            *l = new;
        }
        changed
    }
    pub fn available(&self) -> impl Iterator<Item = &Line> {
        self.lines.iter().filter(|l| l.in_stock)
    }
    pub fn count(&self) -> i64 {
        self.lines.iter().map(|l| l.qty).sum()
    }
    pub fn subtotal(&self) -> i64 {
        self.available().map(|l| l.price * l.qty).sum()
    }
    pub fn combo_lines(&self) -> impl Iterator<Item = ComboLine<'_>> {
        self.available().map(|l| ComboLine { category: &l.category, price: l.price, regular_price: l.regular_price, qty: l.qty })
    }
}
