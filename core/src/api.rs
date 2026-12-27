//! All contact with the shop's server. Pages that were opened before are kept, and shown when there is no internet.
use crate::{cart::Cart, checks::Fields, models::*, search::{self, Query}, settings::Settings, store::Store};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::sync::{Arc, RwLock};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ApiError {
    pub message: String,
    /// The server's answer (400, 401 …). 0 = no answer: no internet, or the server is down.
    pub status: u16,
    pub fields: Fields,
}
impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for ApiError {}

pub type Result<T> = std::result::Result<T, ApiError>;

/// `saved` = shown from the phone because there is no internet; prices and stock may have changed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page<T> {
    pub data: T,
    pub saved: bool,
}

#[derive(Default, Serialize, Deserialize)]
struct UserAnswer {
    #[serde(default)]
    user: Option<User>,
}

const SESSION: &str = "session";
const COOKIE: &str = "pcp_session";

struct Inner {
    base: String,
    http: reqwest::Client,
    store: Store,
    session: RwLock<Option<String>>,
    catalog: RwLock<Arc<Vec<Product>>>,
}
#[derive(Clone)]
pub struct Api(Arc<Inner>);
impl PartialEq for Api {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Api {
    pub fn new(base: &str, store: Store) -> Api {
        let http = reqwest::Client::builder();
        #[cfg(not(target_arch = "wasm32"))]
        let http = http
            .user_agent(concat!("PCParadiseApp/", env!("CARGO_PKG_VERSION"), " (Android; Mobile)"))
            .connect_timeout(std::time::Duration::from_secs(12))
            .timeout(std::time::Duration::from_secs(40))
            // The sign-in must never follow a redirect to another address.
            .redirect(reqwest::redirect::Policy::none());
        Api(Arc::new(Inner {
            base: base.trim_end_matches('/').to_string(),
            http: http.build().unwrap_or_default(),
            session: RwLock::new(store.get(SESSION)),
            catalog: RwLock::new(Arc::new(store.get("catalog").unwrap_or_default())),
            store,
        }))
    }
    pub fn store(&self) -> &Store {
        &self.0.store
    }
    /// Signed in on this phone, as far as the phone knows.
    pub fn has_session(&self) -> bool {
        self.0.session.read().unwrap().is_some()
    }
    /// The full address of a picture: uploaded ones come as /uploads/…
    pub fn picture(&self, path: &str) -> String {
        if path.starts_with('/') { format!("{}{path}", self.0.base) } else { path.to_string() }
    }

    async fn send<T: DeserializeOwned>(&self, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<T> {
        let mut req = self.0.http.request(method, format!("{}/api{path}", self.0.base));
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(token) = self.0.session.read().unwrap().as_ref() {
            req = req.header("Cookie", format!("{COOKIE}={token}"));
        }
        if let Some(b) = &body {
            req = req.json(b);
        }
        let offline = |_| ApiError { message: "No internet connection. Check your data or Wi-Fi and try again.".into(), ..Default::default() };
        let res = req.send().await.map_err(offline)?;
        let status = res.status();
        self.keep_session(res.headers());
        let text = res.text().await.map_err(offline)?;
        if status.is_success() {
            return serde_json::from_str(&text).map_err(|e| ApiError { message: format!("The app could not read the shop's answer ({e})."), status: status.as_u16(), ..Default::default() });
        }
        let v: Value = serde_json::from_str(&text).unwrap_or_default();
        let fields = v["fields"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect();
        let message = v["error"].as_str().map_or_else(|| format!("The shop's server had a problem ({}). Try again.", status.as_u16()), String::from);
        Err(ApiError { message, status: status.as_u16(), fields })
    }

    fn keep_session(&self, headers: &reqwest::header::HeaderMap) {
        for c in headers.get_all("set-cookie").iter().filter_map(|h| h.to_str().ok()) {
            let Some(value) = c.split(';').next().and_then(|c| c.trim().strip_prefix(COOKIE)?.strip_prefix('=')) else { continue };
            let token = Some(value.to_string()).filter(|v| !v.is_empty());
            match &token {
                Some(t) => self.0.store.set(SESSION, t),
                None => self.0.store.remove(SESSION),
            }
            *self.0.session.write().unwrap() = token;
        }
    }

    async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        self.send(reqwest::Method::GET, path, None).await
    }
    async fn post<T: DeserializeOwned>(&self, path: &str, body: Value) -> Result<T> {
        self.send(reqwest::Method::POST, path, Some(body)).await
    }
    /// From the server, or the copy on the phone when there is no internet.
    async fn page<T: DeserializeOwned + Serialize>(&self, path: &str) -> Result<Page<T>> {
        match self.get::<T>(path).await {
            Ok(data) => {
                self.0.store.set(path, &data);
                Ok(Page { data, saved: false })
            }
            Err(e) if e.status == 0 || e.status >= 500 => self.0.store.get(path).map(|data| Page { data, saved: true }).ok_or(e),
            Err(e) => Err(e),
        }
    }

    // ----- shop -----
    pub async fn settings(&self) -> Settings {
        self.page("/settings").await.map(|p| p.data).unwrap_or_default()
    }
    pub async fn home(&self) -> Result<Page<Home>> {
        self.page("/home").await
    }
    pub async fn categories(&self) -> Result<Page<Vec<Category>>> {
        let mut p: Page<Vec<Category>> = self.page("/categories").await?;
        p.data.retain(|c| c.count > 0);
        Ok(p)
    }
    pub async fn product(&self, slug: &str) -> Result<Page<ProductPage>> {
        self.page(&format!("/products/{}", crate::checks::url_encode(slug))).await
    }
    /// Lists and search. Not saved one by one: without internet the copy of the catalog answers.
    pub async fn products(&self, q: &Query) -> Result<Page<Results>> {
        match self.get(&q.to_url()).await {
            Ok(data) => Ok(Page { data, saved: false }),
            Err(e) if e.status == 0 || e.status >= 500 => {
                let all = self.catalog();
                if all.is_empty() { Err(e) } else { Ok(Page { data: search::search(&all, q), saved: true }) }
            }
            Err(e) => Err(e),
        }
    }

    // ----- the copy of the catalog on the phone -----
    pub fn catalog(&self) -> Arc<Vec<Product>> {
        self.0.catalog.read().unwrap().clone()
    }
    /// Fetches the whole catalog, without the long descriptions. All pages or nothing.
    pub async fn sync_catalog(&self) -> Result<usize> {
        let mut all: Vec<Product> = vec![];
        let mut page = 1;
        loop {
            let r: Results = self.get(&format!("/products?limit=96&sort=name&page={page}")).await?;
            all.extend(r.items.into_iter().map(Product::slim));
            if page >= r.pages {
                break;
            }
            page += 1;
        }
        self.0.store.set("catalog", &all);
        let n = all.len();
        *self.0.catalog.write().unwrap() = Arc::new(all);
        Ok(n)
    }

    // ----- account -----
    pub async fn me(&self) -> Result<Option<User>> {
        Ok(self.get::<UserAnswer>("/auth/me").await?.user)
    }
    /// `code` = two-factor code, when the account uses it (the server answers with fields.code first).
    pub async fn login(&self, login: &str, password: &str, code: &str) -> Result<Option<User>> {
        let mut body = json!({ "login": login.trim(), "password": password, "keep": true });
        if !code.trim().is_empty() {
            body["code"] = json!(code.trim());
        }
        Ok(self.post::<UserAnswer>("/auth/login", body).await?.user)
    }
    pub async fn register(&self, name: &str, email: &str, phone: &str, password: &str) -> Result<Option<User>> {
        let body = json!({ "name": name, "email": email, "phone": phone, "password": password });
        Ok(self.post::<UserAnswer>("/auth/register", body).await?.user)
    }
    /// Signs out on the phone even when the server can't be reached.
    pub async fn logout(&self) {
        let _ = self.post::<Value>("/auth/logout", json!({})).await;
        self.0.store.remove(SESSION);
        *self.0.session.write().unwrap() = None;
    }
    pub async fn save_wishlist(&self, slugs: &[String]) -> Result<Option<User>> {
        Ok(self.send::<UserAnswer>(reqwest::Method::PUT, "/me/wishlist", Some(json!({ "slugs": slugs }))).await?.user)
    }

    // ----- orders -----
    pub async fn check_coupon(&self, code: &str, phone: &str, cart: &Cart) -> Result<Coupon> {
        self.post("/coupons/check", json!({ "code": code.trim(), "phone": phone, "items": items(cart) })).await
    }
    pub async fn place_order(&self, o: &NewOrder, cart: &Cart) -> Result<Placed> {
        let a = &o.address;
        let phone: String = a.phone.chars().filter(|c| !c.is_whitespace() && *c != '-').collect();
        let address = if o.zone == "pickup" {
            json!({ "name": a.name.trim(), "phone": phone })
        } else {
            json!({ "name": a.name.trim(), "phone": phone, "line": a.line.trim(), "area": a.area.trim(), "district": a.district })
        };
        let mut body = json!({ "zone": o.zone, "address": address, "note": o.note.trim(), "saveAddress": o.save_address, "items": items(cart) });
        if !o.email.trim().is_empty() {
            body["email"] = json!(o.email.trim());
        }
        if !o.coupon.is_empty() {
            body["coupon"] = json!(o.coupon);
        }
        self.post("/orders", body).await
    }
    pub async fn orders(&self) -> Result<Vec<Order>> {
        #[derive(Deserialize)]
        struct A {
            orders: Vec<Order>,
        }
        Ok(self.get::<A>("/me/orders").await?.orders)
    }
    pub async fn track(&self, number: &str, phone: &str) -> Result<Order> {
        #[derive(Deserialize)]
        struct A {
            order: Order,
        }
        Ok(self.post::<A>("/orders/track", json!({ "order": number, "phone": phone })).await?.order)
    }
    pub async fn cancel(&self, id: &str, reason: &str) -> Result<()> {
        self.post::<Value>(&format!("/me/orders/{}/cancel", crate::checks::url_encode(id)), json!({ "reason": reason })).await.map(|_| ())
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NewOrder {
    pub zone: String,
    pub address: Address,
    pub note: String,
    pub email: String,
    pub coupon: String,
    pub save_address: bool,
}

fn items(cart: &Cart) -> Value {
    cart.available().map(|l| json!({ "slug": l.slug, "qty": l.qty, "variant": l.variant })).collect()
}
