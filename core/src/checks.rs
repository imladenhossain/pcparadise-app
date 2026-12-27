//! Checks and formats shared by the screens. The checks match the server's, so mistakes show before anything is sent.
use crate::models::Address;
use std::collections::BTreeMap;

pub type Fields = BTreeMap<String, String>;

pub const DISTRICTS: [&str; 64] = [
    "Bagerhat", "Bandarban", "Barguna", "Barishal", "Bhola", "Bogura", "Brahmanbaria", "Chandpur", "Chapai Nawabganj", "Chattogram",
    "Chuadanga", "Cox's Bazar", "Cumilla", "Dhaka", "Dinajpur", "Faridpur", "Feni", "Gaibandha", "Gazipur", "Gopalganj", "Habiganj",
    "Jamalpur", "Jashore", "Jhalokathi", "Jhenaidah", "Joypurhat", "Khagrachhari", "Khulna", "Kishoreganj", "Kurigram", "Kushtia",
    "Lakshmipur", "Lalmonirhat", "Madaripur", "Magura", "Manikganj", "Meherpur", "Moulvibazar", "Munshiganj", "Mymensingh", "Naogaon",
    "Narail", "Narayanganj", "Narsingdi", "Natore", "Netrokona", "Nilphamari", "Noakhali", "Pabna", "Panchagarh", "Patuakhali",
    "Pirojpur", "Rajbari", "Rajshahi", "Rangamati", "Rangpur", "Satkhira", "Shariatpur", "Sherpur", "Sirajganj", "Sunamganj",
    "Sylhet", "Tangail", "Thakurgaon",
];

/// ৳1,23,456 – commas the way they are written in Bangladesh.
pub fn taka(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let (head, tail) = digits.split_at(digits.len().saturating_sub(3));
    let mut out = String::new();
    for (i, c) in head.chars().enumerate() {
        if i > 0 && (head.len() - i) % 2 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if !head.is_empty() {
        out.push(',');
    }
    format!("{}৳{out}{tail}", if n < 0 { "−" } else { "" })
}

/// Bangladeshi mobile number: 01[3-9]XXXXXXXX, with or without +88. Spaces and dashes are fine.
pub fn phone_ok(s: &str) -> bool {
    let s: String = s.trim().chars().filter(|c| !c.is_whitespace() && *c != '-').collect();
    let s = s.strip_prefix("+88").or_else(|| s.strip_prefix("88")).unwrap_or(&s);
    let b = s.as_bytes();
    b.len() == 11 && b.iter().all(u8::is_ascii_digit) && s.starts_with("01") && (b'3'..=b'9').contains(&b[2])
}

pub fn email_ok(s: &str) -> bool {
    let s = s.trim();
    let Some((name, host)) = s.split_once('@') else { return false };
    !name.is_empty() && !s.contains(char::is_whitespace) && !host.contains('@')
        && host.rsplit_once('.').is_some_and(|(h, end)| !h.is_empty() && end.chars().count() >= 2)
}

pub fn address_problems(a: &Address, pickup: bool) -> Fields {
    let mut f = Fields::new();
    let mut put = |k: &str, v: &str| f.insert(k.into(), v.into());
    if a.name.trim().chars().count() < 2 {
        put("name", if pickup { "Enter your name." } else { "Enter the receiver’s name." });
    }
    if !phone_ok(&a.phone) {
        put("phone", "Enter a valid Bangladeshi mobile number (01XXXXXXXXX).");
    }
    if !pickup {
        if a.line.trim().chars().count() < 5 {
            put("line", "Enter the house, road and area.");
        }
        if !DISTRICTS.contains(&a.district.as_str()) {
            put("district", "Choose a district.");
        }
    }
    f
}

/// For links such as WhatsApp messages and search addresses.
pub fn url_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}
