//! What the shop's server sends. Every field has a default, so a new or missing field never breaks the app.
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

/// null counts as "nothing".
fn or_empty<'de, D: Deserializer<'de>, T: Default + Deserialize<'de>>(d: D) -> Result<T, D::Error> {
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}
/// Taka amounts are whole numbers in the app; the server may send 120 or 120.0.
fn taka_num<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
    Ok(Option::<f64>::deserialize(d)?.unwrap_or_default().round() as i64)
}
fn taka_opt<'de, D: Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
    Ok(Option::<f64>::deserialize(d)?.map(|n| n.round() as i64))
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Variant {
    pub name: String,
    pub image: Option<String>,
    pub sku: Option<String>,
    #[serde(deserialize_with = "taka_opt")]
    pub price: Option<i64>,
    #[serde(deserialize_with = "taka_opt")]
    pub regular_price: Option<i64>,
    pub in_stock: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Product {
    pub sku: String,
    pub name: String,
    pub slug: String,
    #[serde(deserialize_with = "or_empty")]
    pub category: String,
    #[serde(deserialize_with = "or_empty")]
    pub category_slug: String,
    #[serde(deserialize_with = "or_empty")]
    pub brand: String,
    #[serde(deserialize_with = "taka_num")]
    pub price: i64,
    #[serde(deserialize_with = "taka_opt")]
    pub regular_price: Option<i64>,
    pub in_stock: bool,
    #[serde(deserialize_with = "or_empty")]
    pub warranty: String,
    pub no_warranty: bool,
    #[serde(deserialize_with = "or_empty")]
    pub features: Vec<String>,
    #[serde(deserialize_with = "or_empty")]
    pub specs: Map<String, Value>,
    #[serde(deserialize_with = "or_empty")]
    pub description: String,
    #[serde(deserialize_with = "or_empty")]
    pub description_html: String,
    #[serde(deserialize_with = "or_empty")]
    pub package_contents: String,
    #[serde(deserialize_with = "or_empty")]
    pub images: Vec<String>,
    #[serde(deserialize_with = "or_empty")]
    pub variants: Vec<Variant>,
    pub option_name: Option<String>,
    pub rating: Option<f64>,
    pub review_count: Option<i64>,
    #[serde(deserialize_with = "or_empty")]
    pub sort_order: i64,
}

impl Product {
    /// Taka saved against the crossed-out price (0 = not on sale).
    pub fn saving(&self) -> i64 {
        self.regular_price.filter(|r| *r > self.price).map_or(0, |r| r - self.price)
    }
    /// The product has a real choice (colour, switch …) that must be made before it goes in the cart.
    pub fn has_options(&self) -> bool {
        self.variants.len() > 1
    }
    pub fn variant(&self, name: &str) -> Option<&Variant> {
        self.variants.iter().find(|v| v.name == name)
    }
    /// The product as the chosen option sells it: that option's own price and stock when it has them.
    pub fn with_variant(&self, name: Option<&str>) -> Product {
        let mut p = self.clone();
        if let Some(v) = name.and_then(|n| self.variant(n)) {
            if let Some(price) = v.price {
                p.price = price;
                p.regular_price = v.regular_price;
            }
            if let Some(stock) = v.in_stock {
                p.in_stock = stock;
            }
        }
        p
    }
    /// Only what lists, search and the cart need: keeps the offline copy small.
    pub fn slim(mut self) -> Product {
        self.description.clear();
        self.description_html.clear();
        self.package_contents.clear();
        self.images.truncate(1);
        self
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Category {
    pub slug: String,
    pub name: String,
    pub count: i64,
    pub image: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Home {
    #[serde(deserialize_with = "or_empty")]
    pub categories: Vec<Category>,
    #[serde(deserialize_with = "or_empty")]
    pub recommended: Vec<Product>,
    #[serde(deserialize_with = "or_empty")]
    pub deals: Vec<Product>,
    #[serde(deserialize_with = "or_empty")]
    pub top_deals_for_you: Vec<Product>,
    #[serde(deserialize_with = "or_empty")]
    pub brands: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FacetValue {
    pub value: String,
    pub label: Option<String>,
    pub count: i64,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpecFacet {
    pub key: String,
    pub label: String,
    pub values: Vec<FacetValue>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Facets {
    pub categories: Vec<FacetValue>,
    pub brands: Vec<FacetValue>,
    pub specs: Vec<SpecFacet>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Results {
    pub items: Vec<Product>,
    pub total: i64,
    pub page: i64,
    pub pages: i64,
    pub facets: Facets,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ProductPage {
    pub product: Product,
    pub related: Vec<Product>,
    pub also_viewed: Vec<Product>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Address {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub label: String,
    pub name: String,
    pub phone: String,
    #[serde(deserialize_with = "or_empty")]
    pub line: String,
    #[serde(deserialize_with = "or_empty")]
    pub area: String,
    #[serde(deserialize_with = "or_empty")]
    pub district: String,
    pub is_default: bool,
}
impl Address {
    pub fn one_line(&self) -> String {
        [&self.line, &self.area, &self.district].into_iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(", ")
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct User {
    pub id: String,
    pub name: String,
    pub email: String,
    pub phone: String,
    pub wishlist: Vec<String>,
    pub addresses: Vec<Address>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct OrderItem {
    pub slug: String,
    pub sku: String,
    pub name: String,
    #[serde(deserialize_with = "taka_num")]
    pub price: i64,
    pub qty: i64,
    pub variant: Option<String>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OrderStep {
    pub status: String,
    pub at: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Order {
    pub id: String,
    pub status: Option<String>,
    pub zone: String,
    pub items: Vec<OrderItem>,
    #[serde(deserialize_with = "taka_num")]
    pub subtotal: i64,
    #[serde(deserialize_with = "taka_num")]
    pub delivery_charge: i64,
    #[serde(deserialize_with = "taka_num")]
    pub discount: i64,
    pub discount_label: Option<String>,
    #[serde(deserialize_with = "taka_num")]
    pub total: i64,
    #[serde(deserialize_with = "or_empty")]
    pub address: Address,
    #[serde(deserialize_with = "or_empty")]
    pub created_at: String,
    #[serde(deserialize_with = "or_empty")]
    pub tracking_no: String,
    #[serde(deserialize_with = "or_empty")]
    pub history: Vec<OrderStep>,
}
impl Order {
    /// The number the customer knows: #A1B2C3.
    pub fn number(&self) -> String {
        let chars: Vec<char> = self.id.chars().collect();
        format!("#{}", chars[chars.len().saturating_sub(6)..].iter().collect::<String>().to_uppercase())
    }
    pub fn status(&self) -> &str {
        self.status.as_deref().unwrap_or("Requested")
    }
    /// The customer can cancel until the shop packs the order.
    pub fn can_cancel(&self) -> bool {
        matches!(self.status(), "Requested" | "Confirmed") && self.tracking_no.is_empty()
    }
}

/// The account made for a guest who ordered with an email. The password is only shown once.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct NewAccount {
    pub created: bool,
    pub existing: bool,
    pub linked: bool,
    pub login: String,
    pub password: Option<String>,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Placed {
    pub order: Order,
    pub user: Option<User>,
    pub account: Option<NewAccount>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Coupon {
    pub code: String,
    #[serde(deserialize_with = "taka_num")]
    pub amount: i64,
    #[serde(deserialize_with = "taka_num")]
    pub discount: i64,
    pub label: String,
    pub combo_better: bool,
}
