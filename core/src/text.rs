//! Product texts: specification names, and the overview's HTML cut down to safe, plain formatting.

/// "maxDpi" -> "Max DPI". Same names as the website where a key alone would read badly.
pub fn spec_label(key: &str) -> String {
    let known = match key {
        "maxDpi" => "Max DPI",
        "interface" => "Connectivity",
        "input" => "Input",
        "charging" => "Charging Port",
        "bays" => "Number of Bays",
        "buttons" => "Number of Buttons",
        "busInterface" => "Interface",
        "casLatency" => "CAS Latency",
        "cpuBrand" => "Processor Brand",
        "cpuSocket" => "Socket Support",
        "efficiencyRating" => "80 PLUS Rating",
        "fanCount" => "Number of Fans",
        "gpu" => "Graphics",
        "gpuBrand" => "GPU Manufacturer",
        "gpuModel" => "GPU Chipset",
        "gpuSeries" => "GPU Series",
        "hallEffect" => "Hall Effect",
        "hdr" => "HDR",
        "hotSwappable" => "Hot-Swappable",
        "maxCpuCoolerHeight" => "Max CPU Cooler Height",
        "maxGpuLength" => "Max GPU Length",
        "memory" => "Memory (RAM)",
        "motherboardFormFactor" => "Motherboard Support",
        "padSize" => "Size",
        "portType" => "Ports",
        "productType" => "Type",
        "psuFormFactor" => "PSU Support",
        "rgb" => "RGB",
        _ => "",
    };
    if !known.is_empty() {
        return known.into();
    }
    let mut out = String::new();
    for (i, c) in key.chars().enumerate() {
        if i == 0 {
            out.extend(c.to_uppercase());
        } else {
            if c.is_uppercase() {
                out.push(' ');
            }
            out.push(c);
        }
    }
    out
}

const KEEP: [&str; 20] = ["p", "br", "ul", "ol", "li", "strong", "b", "em", "i", "h1", "h2", "h3", "h4", "h5", "table", "thead", "tbody", "tr", "td", "th"];

/// Keeps only simple formatting tags, without any of their attributes. Scripts, styles, links and pictures are left out,
/// so a product text can never run anything inside the app.
pub fn clean_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        if let Some(r) = rest.strip_prefix("<!--") {
            rest = r.find("-->").map_or("", |e| &r[e + 3..]);
            continue;
        }
        let Some(end) = rest.find('>') else {
            out.push_str("&lt;");
            out.push_str(&rest[1..].replace('<', "&lt;"));
            return out;
        };
        let tag = &rest[1..end];
        rest = &rest[end + 1..];
        let closing = tag.starts_with('/');
        let name: String = tag.trim_start_matches('/').chars().take_while(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
        if !closing && (name == "script" || name == "style") {
            let low = rest.to_ascii_lowercase();
            rest = low.find(&format!("</{name}")).and_then(|s| rest[s..].find('>').map(|e| &rest[s + e + 1..])).unwrap_or("");
        } else if KEEP.contains(&name.as_str()) {
            out.push_str(&format!("<{}{name}>", if closing { "/" } else { "" }));
        }
    }
    out.push_str(rest);
    out
}

/// What an order status means for the customer. Same words as the website.
pub fn status_note(s: &str) -> &'static str {
    match s {
        "Requested" => "Order placed. We call you to confirm it before shipping.",
        "Confirmed" => "Confirmed on the phone. We are packing your order.",
        "Packed" => "Packed and ready for the courier.",
        "Shipped" => "Handed to the courier.",
        "Delivered" => "Delivered. Thank you for shopping with us!",
        "Cancelled" => "This order was cancelled.",
        "Returned" => "This order was returned.",
        _ => "",
    }
}
