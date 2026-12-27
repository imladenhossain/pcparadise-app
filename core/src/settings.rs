//! Shop settings: delivery options and the bundle discount. Changed by the shop in Admin > Website settings;
//! the values here are the website's own defaults (client/src/config/site.ts and combo.ts).
use serde::{Deserialize, Serialize};

pub const WHATSAPP: &str = "01330-008899";
pub const WHATSAPP_INTL: &str = "8801330008899";
pub const SHOP_ADDRESSES: [&str; 2] = ["Janpur, Sirajganj Sadar, Sirajganj", "Horina Pipulbaria Bazar, Sirajganj"];

#[derive(Clone, Debug, PartialEq)]
pub struct Delivery {
    pub id: String,
    pub label: String,
    pub charge: i64,
    pub extra_kg: i64,
    pub time: String,
    pub payment: String,
    pub on: bool,
    pub address: String,
}

/// What the server sends for one delivery option: only the parts the shop changed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct SavedDelivery {
    id: String,
    label: Option<String>,
    charge: Option<f64>,
    extra_kg: Option<f64>,
    time: Option<String>,
    payment: Option<String>,
    on: Option<bool>,
    address: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Announcement {
    pub text: String,
    pub to: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    delivery: Option<Vec<SavedDelivery>>,
    combo: Option<ComboRules>,
    pub announcement: Option<Announcement>,
}

impl Settings {
    /// The delivery options customers can choose now, with their current charges.
    pub fn delivery(&self) -> Vec<Delivery> {
        let base = [
            ("steadfast", "Steadfast Courier", 120, 20, "Inside Dhaka 1–2 days, outside Dhaka 2–4 days", "Cash on delivery"),
            ("speedpost", "BD Speed Post", 20, 5, "3–5 days", "Full payment in advance (no cash on delivery)"),
            ("pickup", "Store Pickup", 0, 0, "Collect from our shop", "Pay at the shop"),
        ];
        base.into_iter()
            .map(|(id, label, charge, extra, time, payment)| {
                let s = self.delivery.iter().flatten().find(|d| d.id == id).cloned().unwrap_or_default();
                let text = |v: Option<String>, d: &str| v.filter(|t| !t.is_empty()).unwrap_or_else(|| d.to_string());
                Delivery {
                    id: id.into(),
                    label: text(s.label, label),
                    charge: s.charge.map_or(charge, |n| n.round() as i64),
                    extra_kg: s.extra_kg.map_or(extra, |n| n.round() as i64),
                    time: text(s.time, time),
                    payment: text(s.payment, payment),
                    on: s.on.unwrap_or(true),
                    address: s.address.unwrap_or_default(),
                }
            })
            .filter(|d| d.on)
            .collect()
    }
    pub fn combo(&self) -> ComboRules {
        self.combo.clone().unwrap_or_default()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tier {
    pub items: usize,
    pub percent: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ComboRules {
    pub enabled: bool,
    pub tiers: Vec<Tier>,
    pub min_price: i64,
    pub max_discount: i64,
    pub sale_items: bool,
    pub groups: Vec<String>,
}
const GROUPS: [(&str, &[&str]); 13] = [
    ("keyboard", &["keyboards"]),
    ("mouse", &["mice"]),
    ("combo", &["keyboard-mouse-combos"]),
    ("audio", &["headphones", "earbuds", "earphones"]),
    ("pad", &["mouse-pads"]),
    ("speaker", &["speakers"]),
    ("mic", &["microphones"]),
    ("webcam", &["webcams-streaming"]),
    ("hub", &["hubs-docks"]),
    ("stand", &["laptop-stands", "stands-mounts"]),
    ("cooler", &["laptop-coolers"]),
    ("gamepad", &["gamepads"]),
    ("mobile", &["mobile-accessories"]),
];
impl Default for ComboRules {
    fn default() -> Self {
        let tier = |items, percent| Tier { items, percent };
        ComboRules {
            enabled: true,
            tiers: vec![tier(2, 3.0), tier(3, 5.0), tier(4, 7.0), tier(5, 10.0)],
            min_price: 300,
            max_discount: 3000,
            sale_items: true,
            groups: GROUPS.iter().map(|g| g.0.to_string()).collect(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Combo {
    pub amount: i64,
    pub label: String,
    /// (more accessories needed, percent they unlock)
    pub next: Option<(usize, f64)>,
}

pub struct ComboLine<'a> {
    pub category: &'a str,
    pub price: i64,
    pub regular_price: Option<i64>,
    pub qty: i64,
}

/// The bundle discount: the same sum as the server's (combo.ts). The server works it out again for every order.
pub fn combo_discount<'a>(lines: impl IntoIterator<Item = ComboLine<'a>>, r: &ComboRules) -> Combo {
    let mut tiers: Vec<&Tier> = r.tiers.iter().filter(|t| t.items > 0 && t.percent > 0.0).collect();
    tiers.sort_by_key(|t| t.items);
    if !r.enabled || tiers.is_empty() {
        return Combo::default();
    }
    let mut counted: Vec<&str> = vec![];
    let mut eligible = 0;
    for l in lines {
        let group = GROUPS.iter().find(|(id, cats)| r.groups.iter().any(|g| g == id) && cats.contains(&l.category));
        let on_sale = l.regular_price.is_some_and(|p| p > l.price);
        let Some((id, _)) = group else { continue };
        if l.price < r.min_price || (!r.sale_items && on_sale) {
            continue;
        }
        if !counted.contains(id) {
            counted.push(id);
        }
        eligible += l.price * l.qty.max(1);
    }
    let n = counted.len();
    let next = tiers.iter().find(|t| t.items > n).map(|t| (t.items - n, t.percent));
    let Some(tier) = tiers.iter().rev().find(|t| n >= t.items) else { return Combo { next, ..Default::default() } };
    let mut amount = (eligible as f64 * tier.percent / 100.0).floor() as i64;
    if r.max_discount > 0 {
        amount = amount.min(r.max_discount);
    }
    Combo { amount, label: format!("Bundle discount ({n} accessories, {}%)", tier.percent), next }
}
