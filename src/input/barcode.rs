use crate::domain::ItemCategory;
use crate::storage::CachedProduct;
use crate::storage::db::BarcodeApiKeys;
use anyhow::{Context, Result};
use image::DynamicImage;
#[cfg(test)]
use image::GrayImage;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarcodeFormat {
    Ean13,
    UpcA,
    Ean8,
}

impl BarcodeFormat {
    pub fn label(self) -> &'static str {
        match self {
            BarcodeFormat::Ean13 => "EAN-13",
            BarcodeFormat::UpcA => "UPC-A",
            BarcodeFormat::Ean8 => "EAN-8",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedBarcode {
    pub code: String,
    pub format: BarcodeFormat,
    pub confidence: u32,
}

const L_CODES: [[u8; 4]; 10] = [
    [3, 2, 1, 1], // 0
    [2, 2, 2, 1], // 1
    [2, 1, 2, 2], // 2
    [1, 4, 1, 1], // 3
    [1, 1, 3, 2], // 4
    [1, 2, 3, 1], // 5
    [1, 1, 1, 4], // 6
    [1, 3, 1, 2], // 7
    [1, 2, 1, 3], // 8
    [3, 1, 1, 2], // 9
];

const EAN13_PARITY: [[u8; 6]; 10] = [
    [0, 0, 0, 0, 0, 0], // 0 (also UPC-A!)
    [0, 0, 1, 0, 1, 1], // 1
    [0, 0, 1, 1, 0, 1], // 2
    [0, 0, 1, 1, 1, 0], // 3
    [0, 1, 0, 0, 1, 1], // 4
    [0, 1, 1, 0, 0, 1], // 5
    [0, 1, 1, 1, 0, 0], // 6
    [0, 1, 0, 1, 0, 1], // 7
    [0, 1, 0, 1, 1, 0], // 8
    [0, 1, 1, 0, 1, 0], // 9
];

pub fn validate_check_digit(code: &str) -> bool {
    let digits: Vec<u32> = code.chars().filter_map(|c| c.to_digit(10)).collect();
    if digits.len() != code.len() {
        return false;
    }
    match digits.len() {
        8 => {
            let sum: u32 = digits[..7]
                .iter()
                .enumerate()
                .map(|(i, &d)| if i % 2 == 0 { d * 3 } else { d })
                .sum();
            (10 - (sum % 10)) % 10 == digits[7]
        }
        12 => {
            let sum: u32 = digits[..11]
                .iter()
                .enumerate()
                .map(|(i, &d)| if i % 2 == 0 { d * 3 } else { d })
                .sum();
            (10 - (sum % 10)) % 10 == digits[11]
        }
        13 => {
            let sum: u32 = digits[..12]
                .iter()
                .enumerate()
                .map(|(i, &d)| if i % 2 == 0 { d } else { d * 3 })
                .sum();
            (10 - (sum % 10)) % 10 == digits[12]
        }
        _ => false,
    }
}

pub fn decode_barcode_from_path(path: &Path) -> Result<Option<DecodedBarcode>> {
    let img = image::open(path)
        .with_context(|| format!("Failed to open image at {}", path.display()))?;
    Ok(decode_barcode_from_image(&img))
}

/// Pure-Rust adaptive-threshold EAN-13 / UPC-A / EAN-8 decoder.
/// Scans both horizontal rows and vertical columns so portrait-held Android sensors work directly.
pub fn decode_barcode_from_image(img: &DynamicImage) -> Option<DecodedBarcode> {
    let gray = img.to_luma8();
    let (w, h) = gray.dimensions();
    if w < 67 && h < 67 {
        return None;
    }

    let mut votes: HashMap<String, (u32, BarcodeFormat)> = HashMap::new();
    let mut line_buf: Vec<u8> = Vec::with_capacity(w.max(h) as usize);

    // 1. Horizontal scanlines (biased toward the center where the guide frame sits).
    if w >= 67 && h > 0 {
        let step_y = (h / 44).max(1);
        for y in (0..h).step_by(step_y as usize) {
            line_buf.clear();
            for x in 0..w {
                line_buf.push(gray.get_pixel(x, y)[0]);
            }
            record_scanline_votes(&line_buf, &mut votes);
        }
    }

    // 2. Always also scan vertical columns (Android rear cameras are mounted rotated 90°).
    if h >= 67 && w > 0 {
        let step_x = (w / 44).max(1);
        for x in (0..w).step_by(step_x as usize) {
            line_buf.clear();
            for y in 0..h {
                line_buf.push(gray.get_pixel(x, y)[0]);
            }
            record_scanline_votes(&line_buf, &mut votes);
        }
    }

    // Pick the candidate with the highest vote count.
    // Requiring >= 2 votes when scanning live camera frames cuts stray false hits dramatically;
    // still accept 1 vote if the line was ultra-clean (e.g. small cropped image).
    votes
        .into_iter()
        .max_by_key(|(_, (count, _))| *count)
        .filter(|(_, (count, _))| *count >= 2 || (w * h) < 120_000)
        .map(|(code, (count, format))| DecodedBarcode {
            code,
            format,
            confidence: (count * 18).clamp(60, 99),
        })
}

fn record_scanline_votes(row: &[u8], votes: &mut HashMap<String, (u32, BarcodeFormat)>) {
    // Pass 1: local adaptive threshold (handles shadows, glare, and curved bottles).
    for bias in [0i32, -8, 8] {
        let runs = adaptive_threshold_to_runs(row, bias);
        if try_vote_runs(runs, votes) {
            return;
        }
    }
    // Pass 2: simple global midpoint fallback for crisp flat images.
    let runs = global_threshold_to_runs(row);
    let _ = try_vote_runs(runs, votes);
}

fn try_vote_runs(
    mut runs: Vec<(bool, u32)>,
    votes: &mut HashMap<String, (u32, BarcodeFormat)>,
) -> bool {
    if runs.len() < 43 {
        return false;
    }
    if add_match(&runs, votes) {
        return true;
    }
    runs.reverse();
    add_match(&runs, votes)
}

fn add_match(runs: &[(bool, u32)], votes: &mut HashMap<String, (u32, BarcodeFormat)>) -> bool {
    if let Some(decoded) = try_decode_ean13(runs) {
        let fmt = if decoded.starts_with('0') && decoded.len() == 13 {
            BarcodeFormat::UpcA
        } else {
            BarcodeFormat::Ean13
        };
        let entry = votes.entry(decoded).or_insert((0, fmt));
        entry.0 += 1;
        return true;
    }
    if let Some(decoded) = try_decode_ean8(runs) {
        let entry = votes.entry(decoded).or_insert((0, BarcodeFormat::Ean8));
        entry.0 += 1;
        return true;
    }
    false
}

/// Fast O(n) prefix-sum local mean thresholding (handles uneven lighting across phone cameras).
fn adaptive_threshold_to_runs(row: &[u8], bias: i32) -> Vec<(bool, u32)> {
    let n = row.len();
    if n < 67 {
        return Vec::new();
    }

    let mut min_v = 255u8;
    let mut max_v = 0u8;
    let mut prefix = Vec::with_capacity(n + 1);
    prefix.push(0u32);
    let mut acc = 0u32;
    for &px in row {
        if px < min_v {
            min_v = px;
        }
        if px > max_v {
            max_v = px;
        }
        acc += px as u32;
        prefix.push(acc);
    }
    if max_v.saturating_sub(min_v) < 22 {
        return Vec::new();
    }

    let radius = (n / 14).clamp(18, 56);
    let mut runs = Vec::with_capacity(80);
    let mut cur_bar = false;
    let mut cur_len = 0u32;

    for (i, &px) in row.iter().enumerate() {
        let lo = i.saturating_sub(radius);
        let hi = (i + radius + 1).min(n);
        let mean = ((prefix[hi] - prefix[lo]) / (hi - lo) as u32) as i32;
        let is_bar = (px as i32) < (mean + bias);

        if cur_len == 0 {
            cur_bar = is_bar;
            cur_len = 1;
        } else if is_bar == cur_bar {
            cur_len += 1;
        } else {
            runs.push((cur_bar, cur_len));
            cur_bar = is_bar;
            cur_len = 1;
        }
    }
    if cur_len > 0 {
        runs.push((cur_bar, cur_len));
    }
    runs
}

fn global_threshold_to_runs(row: &[u8]) -> Vec<(bool, u32)> {
    let min_v = *row.iter().min().unwrap_or(&0) as u32;
    let max_v = *row.iter().max().unwrap_or(&255) as u32;
    if max_v.saturating_sub(min_v) < 22 {
        return Vec::new();
    }
    let thresh = ((min_v + max_v) / 2) as u8;
    let mut runs = Vec::with_capacity(64);
    let mut cur_bar = row[0] < thresh;
    let mut cur_len: u32 = 1;
    for &px in &row[1..] {
        let is_bar = px < thresh;
        if is_bar == cur_bar {
            cur_len += 1;
        } else {
            runs.push((cur_bar, cur_len));
            cur_bar = is_bar;
            cur_len = 1;
        }
    }
    runs.push((cur_bar, cur_len));
    runs
}

fn match_digit(runs: &[(bool, u32)], allow_g: bool) -> Option<(u8, bool)> {
    if runs.len() != 4 {
        return None;
    }
    let total: f32 = runs.iter().map(|r| r.1 as f32).sum();
    if total <= 0.0 {
        return None;
    }
    let unit = total / 7.0;
    let norm = [
        runs[0].1 as f32 / unit,
        runs[1].1 as f32 / unit,
        runs[2].1 as f32 / unit,
        runs[3].1 as f32 / unit,
    ];

    let mut best: Option<(f32, u8, bool)> = None;
    for (digit, pat) in L_CODES.iter().enumerate() {
        let err_l: f32 = (0..4).map(|i| (norm[i] - pat[i] as f32).abs()).sum();
        if best.map_or(true, |(b, _, _)| err_l < b) {
            best = Some((err_l, digit as u8, false));
        }
        if allow_g {
            let err_g: f32 = (0..4).map(|i| (norm[i] - pat[3 - i] as f32).abs()).sum();
            if best.map_or(true, |(b, _, _)| err_g < b) {
                best = Some((err_g, digit as u8, true));
            }
        }
    }

    match best {
        Some((err, digit, is_g)) if err < 1.65 => Some((digit, is_g)),
        _ => None,
    }
}

fn is_guard_3(runs: &[(bool, u32)]) -> bool {
    if runs.len() != 3 || !runs[0].0 || runs[1].0 || !runs[2].0 {
        return false;
    }
    let avg = (runs[0].1 + runs[1].1 + runs[2].1) as f32 / 3.0;
    if avg <= 0.0 {
        return false;
    }
    runs.iter()
        .all(|r| (r.1 as f32 / avg - 1.0).abs() < 0.72)
}

fn is_center_5(runs: &[(bool, u32)]) -> bool {
    if runs.len() != 5 || runs[0].0 || !runs[1].0 || runs[2].0 || !runs[3].0 || runs[4].0 {
        return false;
    }
    let avg = runs.iter().map(|r| r.1 as f32).sum::<f32>() / 5.0;
    if avg <= 0.0 {
        return false;
    }
    runs.iter()
        .all(|r| (r.1 as f32 / avg - 1.0).abs() < 0.72)
}

fn try_decode_ean13(runs: &[(bool, u32)]) -> Option<String> {
    if runs.len() < 59 {
        return None;
    }
    for start in 0..=(runs.len() - 59) {
        if !is_guard_3(&runs[start..start + 3]) {
            continue;
        }
        if !is_center_5(&runs[start + 27..start + 32]) {
            continue;
        }
        if !is_guard_3(&runs[start + 56..start + 59]) {
            continue;
        }

        let mut left_digits = [0u8; 6];
        let mut parities = [0u8; 6];
        let mut ok = true;
        for i in 0..6 {
            let off = start + 3 + i * 4;
            match match_digit(&runs[off..off + 4], true) {
                Some((d, is_g)) => {
                    left_digits[i] = d;
                    parities[i] = if is_g { 1 } else { 0 };
                }
                None => {
                    ok = false;
                    break;
                }
            }
        }
        if !ok {
            continue;
        }
        let first_digit = EAN13_PARITY
            .iter()
            .position(|p| p == &parities)
            .map(|i| i as u8)?;

        let mut right_digits = [0u8; 6];
        for i in 0..6 {
            let off = start + 32 + i * 4;
            match match_digit(&runs[off..off + 4], false) {
                Some((d, _)) => right_digits[i] = d,
                None => {
                    ok = false;
                    break;
                }
            }
        }
        if !ok {
            continue;
        }

        let mut code = String::with_capacity(13);
        code.push((b'0' + first_digit) as char);
        for d in left_digits {
            code.push((b'0' + d) as char);
        }
        for d in right_digits {
            code.push((b'0' + d) as char);
        }
        if validate_check_digit(&code) {
            return Some(code);
        }
    }
    None
}

fn try_decode_ean8(runs: &[(bool, u32)]) -> Option<String> {
    if runs.len() < 43 {
        return None;
    }
    for start in 0..=(runs.len() - 43) {
        if !is_guard_3(&runs[start..start + 3]) {
            continue;
        }
        if !is_center_5(&runs[start + 19..start + 24]) {
            continue;
        }
        if !is_guard_3(&runs[start + 40..start + 43]) {
            continue;
        }

        let mut code = String::with_capacity(8);
        let mut ok = true;
        for i in 0..4 {
            let off = start + 3 + i * 4;
            match match_digit(&runs[off..off + 4], false) {
                Some((d, _)) => code.push((b'0' + d) as char),
                None => {
                    ok = false;
                    break;
                }
            }
        }
        for i in 0..4 {
            if !ok {
                break;
            }
            let off = start + 24 + i * 4;
            match match_digit(&runs[off..off + 4], false) {
                Some((d, _)) => code.push((b'0' + d) as char),
                None => {
                    ok = false;
                    break;
                }
            }
        }
        if ok && validate_check_digit(&code) {
            return Some(code);
        }
    }
    None
}

async fn fetch_json_text(url: &str) -> Result<Option<String>> {
    #[cfg(target_os = "android")]
    {
        crate::platform::http_get_text(url).map_err(|e| anyhow::anyhow!(e))
    }
    #[cfg(not(target_os = "android"))]
    {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .user_agent("CrisperFridgeApp/0.1 (Dioxus Native)")
            .build()?;
        let resp = client.get(url).send().await?;
        if !resp.status().is_success() {
            return Ok(None);
        }
        Ok(Some(resp.text().await?))
    }
}

fn first_non_empty(candidates: &[Option<&str>]) -> Option<String> {
    candidates
        .iter()
        .flatten()
        .map(|s| s.trim())
        .find(|s| !s.is_empty())
        .map(|s| s.to_string())
}

async fn lookup_off(clean: &str) -> Result<Option<CachedProduct>> {
    #[derive(Deserialize)]
    struct OffResponse {
        status: i32,
        product: Option<OffProduct>,
    }
    #[derive(Deserialize)]
    struct OffProduct {
        product_name: Option<String>,
        product_name_en: Option<String>,
        product_name_fr: Option<String>,
        product_name_nl: Option<String>,
        generic_name: Option<String>,
        abbreviated_product_name: Option<String>,
        brands: Option<String>,
        categories_tags: Option<Vec<String>>,
        quantity: Option<String>,
    }

    let fields = "product_name,product_name_en,product_name_fr,product_name_nl,generic_name,abbreviated_product_name,brands,categories_tags,quantity";
    let url = format!("https://world.openfoodfacts.org/api/v2/product/{clean}.json?fields={fields}");
    let Some(text) = fetch_json_text(&url).await? else {
        return Ok(None);
    };
    let body: OffResponse = serde_json::from_str(&text)?;
    if body.status != 1 {
        return Ok(None);
    }
    let Some(prod) = body.product else {
        return Ok(None);
    };
    let Some(name) = first_non_empty(&[
        prod.product_name.as_deref(),
        prod.product_name_en.as_deref(),
        prod.product_name_fr.as_deref(),
        prod.product_name_nl.as_deref(),
        prod.generic_name.as_deref(),
        prod.abbreviated_product_name.as_deref(),
    ]) else {
        return Ok(None);
    };

    let category = infer_category_from_tags(prod.categories_tags.as_deref().unwrap_or(&[]));
    let (default_quantity, unit) = parse_quantity_and_unit(prod.quantity.as_deref().unwrap_or(&name));
    Ok(Some(CachedProduct {
        barcode: clean.to_string(),
        name,
        brand: prod
            .brands
            .map(|b| b.split(',').next().unwrap_or("").trim().to_string())
            .filter(|b| !b.is_empty()),
        category,
        default_quantity,
        unit,
        default_shelf_days: category.default_shelf_life_days(),
        source: "open_food_facts".into(),
    }))
}

async fn lookup_upcitemdb(clean: &str) -> Result<Option<CachedProduct>> {
    #[derive(Deserialize)]
    struct UpcResponse {
        items: Option<Vec<UpcItem>>,
    }
    #[derive(Deserialize)]
    struct UpcItem {
        title: Option<String>,
        brand: Option<String>,
        category: Option<String>,
        size: Option<String>,
    }

    let url = format!("https://api.upcitemdb.com/prod/trial/lookup?upc={clean}");
    let Some(text) = fetch_json_text(&url).await? else {
        return Ok(None);
    };
    let body: UpcResponse = serde_json::from_str(&text)?;
    let Some(item) = body.items.and_then(|v| v.into_iter().next()) else {
        return Ok(None);
    };
    let Some(name) = first_non_empty(&[item.title.as_deref()]) else {
        return Ok(None);
    };

    let cat_tag = item.category.unwrap_or_default();
    let category = infer_category_from_tags(&[cat_tag, name.clone()]);
    let (default_quantity, unit) = parse_quantity_and_unit(item.size.as_deref().unwrap_or(&name));
    Ok(Some(CachedProduct {
        barcode: clean.to_string(),
        name,
        brand: item
            .brand
            .map(|b| b.trim().to_string())
            .filter(|b| !b.is_empty()),
        category,
        default_quantity,
        unit,
        default_shelf_days: category.default_shelf_life_days(),
        source: "upcitemdb".into(),
    }))
}

async fn lookup_ean_search(clean: &str, token: &str) -> Result<Option<CachedProduct>> {
    #[derive(Deserialize)]
    struct EanSearchItem {
        name: Option<String>,
        #[serde(rename = "categoryName")]
        category_name: Option<String>,
    }

    let key_param = if clean.len() == 12 { "upc" } else { "ean" };
    let url = format!(
        "https://api.ean-search.org/api?token={}&op=barcode-lookup&format=json&{key_param}={clean}",
        token.trim()
    );
    let Some(text) = fetch_json_text(&url).await? else {
        return Ok(None);
    };
    let Ok(items) = serde_json::from_str::<Vec<EanSearchItem>>(&text) else {
        return Ok(None);
    };
    let Some(item) = items.into_iter().next() else {
        return Ok(None);
    };
    let Some(name) = first_non_empty(&[item.name.as_deref()]) else {
        return Ok(None);
    };
    let cat_tag = item.category_name.unwrap_or_default();
    let category = infer_category_from_tags(&[cat_tag, name.clone()]);
    let (default_quantity, unit) = parse_quantity_and_unit(&name);
    Ok(Some(CachedProduct {
        barcode: clean.to_string(),
        name,
        brand: None,
        category,
        default_quantity,
        unit,
        default_shelf_days: category.default_shelf_life_days(),
        source: "ean_search".into(),
    }))
}

async fn lookup_barcode_lookup(clean: &str, api_key: &str) -> Result<Option<CachedProduct>> {
    #[derive(Deserialize)]
    struct BlResponse {
        products: Option<Vec<BlProduct>>,
    }
    #[derive(Deserialize)]
    struct BlProduct {
        title: Option<String>,
        brand: Option<String>,
        category: Option<String>,
        size: Option<String>,
    }

    let url = format!(
        "https://api.barcodelookup.com/v3/products?barcode={clean}&key={}",
        api_key.trim()
    );
    let Some(text) = fetch_json_text(&url).await? else {
        return Ok(None);
    };
    let body: BlResponse = serde_json::from_str(&text)?;
    let Some(prod) = body.products.and_then(|v| v.into_iter().next()) else {
        return Ok(None);
    };
    let Some(name) = first_non_empty(&[prod.title.as_deref()]) else {
        return Ok(None);
    };
    let cat_tag = prod.category.unwrap_or_default();
    let category = infer_category_from_tags(&[cat_tag, name.clone()]);
    let (default_quantity, unit) = parse_quantity_and_unit(prod.size.as_deref().unwrap_or(&name));
    Ok(Some(CachedProduct {
        barcode: clean.to_string(),
        name,
        brand: prod
            .brand
            .map(|b| b.trim().to_string())
            .filter(|b| !b.is_empty()),
        category,
        default_quantity,
        unit,
        default_shelf_days: category.default_shelf_life_days(),
        source: "barcode_lookup".into(),
    }))
}

/// Multi-source barcode lookup:
/// 1. Open Food Facts (with EN/FR/NL Belgian name fallbacks)
/// 2. UPCitemdb free trial API fallback (no key required, 100/day)
/// 3. EAN-Search.org (if token configured in Settings)
/// 4. Barcode Lookup v3 (if API key configured in Settings)
pub async fn lookup_barcode_with_keys(
    barcode: &str,
    keys: &BarcodeApiKeys,
) -> Result<Option<CachedProduct>> {
    let clean = barcode.trim();
    if clean.len() < 8 || !clean.chars().all(|c| c.is_ascii_digit()) {
        return Ok(None);
    }

    if let Ok(Some(prod)) = lookup_off(clean).await {
        return Ok(Some(prod));
    }

    if let Some(alt) = if clean.len() == 12 {
        Some(format!("0{clean}"))
    } else if clean.len() == 13 && clean.starts_with('0') {
        Some(clean[1..].to_string())
    } else {
        None
    } {
        if let Ok(Some(mut prod)) = lookup_off(&alt).await {
            prod.barcode = clean.to_string();
            return Ok(Some(prod));
        }
    }

    if let Ok(Some(prod)) = lookup_upcitemdb(clean).await {
        return Ok(Some(prod));
    }

    let ean_token = keys.ean_search_token.trim();
    if !ean_token.is_empty() {
        if let Ok(Some(prod)) = lookup_ean_search(clean, ean_token).await {
            return Ok(Some(prod));
        }
    }

    let bl_key = keys.barcode_lookup_key.trim();
    if !bl_key.is_empty() {
        if let Ok(Some(prod)) = lookup_barcode_lookup(clean, bl_key).await {
            return Ok(Some(prod));
        }
    }

    Ok(None)
}

pub async fn lookup_open_food_facts(barcode: &str) -> Result<Option<CachedProduct>> {
    lookup_barcode_with_keys(barcode, &BarcodeApiKeys::default()).await
}

fn infer_category_from_tags(tags: &[String]) -> ItemCategory {
    let joined = tags.join(" ").to_ascii_lowercase();
    if joined.contains("milk") || joined.contains("yogurt") || joined.contains("cheese") || joined.contains("dairy") {
        ItemCategory::Dairy
    } else if joined.contains("egg") {
        ItemCategory::Eggs
    } else if joined.contains("meat") || joined.contains("fish") || joined.contains("seafood") || joined.contains("poultry") {
        ItemCategory::MeatFish
    } else if joined.contains("vegetable") || joined.contains("fruit") || joined.contains("produce") {
        ItemCategory::Produce
    } else if joined.contains("bread") || joined.contains("bakery") {
        ItemCategory::Bakery
    } else if joined.contains("beverage") || joined.contains("drink") || joined.contains("juice") || joined.contains("beer") || joined.contains("lager") || joined.contains("wine") || joined.contains("soda") || joined.contains("water") {
        ItemCategory::Drinks
    } else if joined.contains("sauce") || joined.contains("condiment") || joined.contains("oil") {
        ItemCategory::Condiments
    } else if joined.contains("pasta") || joined.contains("rice") || joined.contains("grain") {
        ItemCategory::GrainsDry
    } else {
        ItemCategory::Other
    }
}

pub fn format_qty(q: f32) -> String {
    if !q.is_finite() || q <= 0.0 {
        return "1".to_string();
    }
    if (q - q.round()).abs() < 0.005 {
        format!("{}", q.round() as i64)
    } else {
        let s = format!("{q:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// Parses a manually entered quantity string (supports comma decimals and optional unit suffix).
pub fn parse_manual_quantity(raw: &str) -> Option<f32> {
    let trimmed = raw.trim().replace(',', ".");
    let num_str: String = trimmed
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    if num_str.is_empty() {
        return None;
    }
    num_str.parse::<f32>().ok().filter(|v| v.is_finite() && *v > 0.0)
}

/// Parses European/Belgian product quantity strings into `(quantity, unit)`.
/// Examples: "500 g" -> (500, "g"), "1,5 L" -> (1.5, "L"),
/// "35,5 cl" -> (355, "ml"), "6 x 33 cl" -> (1980, "ml"), "12 eggs" -> (12, "pcs").
pub fn parse_quantity_and_unit(raw: &str) -> (f32, String) {
    let lower = raw.to_ascii_lowercase().replace(',', ".");
    let chars: Vec<char> = lower.chars().collect();
    let n = chars.len();

    let parse_unit = |s: &str| -> Option<(f32, &'static str)> {
        let tok: String = s
            .chars()
            .skip_while(|c| c.is_whitespace())
            .take_while(|c| c.is_ascii_alphabetic() || *c == 'œ')
            .collect();
        match tok.as_str() {
            "ml" => Some((1.0, "ml")),
            "cl" => Some((10.0, "ml")),
            "dl" => Some((100.0, "ml")),
            "l" | "lt" | "ltr" | "liter" | "litre" | "liters" | "litres" => Some((1.0, "L")),
            "kg" => Some((1.0, "kg")),
            "g" | "gr" | "gram" | "grams" | "gramme" | "grammes" => Some((1.0, "g")),
            "pcs" | "pc" | "piece" | "pieces" | "stuk" | "stuks" | "unit" | "units"
            | "egg" | "eggs" | "oeuf" | "oeufs" | "œuf" | "œufs" | "pack" | "packs" => {
                Some((1.0, "pcs"))
            }
            _ => None,
        }
    };

    let read_num = |start: usize| -> Option<(f32, usize)> {
        let mut i = start;
        let mut buf = String::new();
        while i < n && (chars[i].is_ascii_digit() || chars[i] == '.') {
            buf.push(chars[i]);
            i += 1;
        }
        if buf.is_empty() || buf == "." {
            return None;
        }
        let val = buf.parse::<f32>().ok()?;
        if !val.is_finite() || val <= 0.0 {
            return None;
        }
        Some((val, i))
    };

    let mut i = 0;
    while i < n {
        // Avoid reading numbers embedded in words (like "b12" or "e401")
        if chars[i].is_ascii_digit() && (i == 0 || !chars[i - 1].is_ascii_alphabetic()) {
            if let Some((first_num, mut j)) = read_num(i) {
                while j < n && chars[j].is_whitespace() {
                    j += 1;
                }
                // Check multipack syntax: "6 x 33 cl" or "6x330ml"
                if j < n && (chars[j] == 'x' || chars[j] == '×') {
                    let mut k = j + 1;
                    while k < n && chars[k].is_whitespace() {
                        k += 1;
                    }
                    if let Some((inner_num, after_inner)) = read_num(k) {
                        let rest: String = chars[after_inner..].iter().collect();
                        if let Some((mult, unit)) = parse_unit(&rest) {
                            let total = first_num * inner_num * mult;
                            if total > 0.0 && total <= 50_000.0 {
                                return (total, unit.to_string());
                            }
                        }
                    }
                }
                // Single quantity + unit: "500 g", "1,5 L", "35,5 cl"
                let rest: String = chars[j..].iter().collect();
                if let Some((mult, unit)) = parse_unit(&rest) {
                    let total = first_num * mult;
                    if total > 0.0 && total <= 50_000.0 {
                        return (total, unit.to_string());
                    }
                }
                i = j;
                continue;
            }
        }
        i += 1;
    }

    (1.0, infer_unit(raw))
}

fn infer_unit(qty: &str) -> String {
    let q = qty.to_ascii_lowercase();
    if q.contains("ml") {
        "ml".into()
    } else if q.contains('l') {
        "L".into()
    } else if q.contains("kg") {
        "kg".into()
    } else if q.contains('g') {
        "g".into()
    } else {
        "pcs".into()
    }
}

#[cfg(test)]
pub fn synthesize_ean13_image(code: &str, module_px: u32, height: u32) -> DynamicImage {
    let digits: Vec<usize> = code
        .chars()
        .map(|c| c.to_digit(10).unwrap() as usize)
        .collect();
    assert_eq!(digits.len(), 13);
    assert!(validate_check_digit(code));

    let mut bits: Vec<bool> = Vec::with_capacity(95);
    bits.extend(std::iter::repeat_n(false, 10));
    bits.extend([true, false, true]);
    let parity = EAN13_PARITY[digits[0]];
    for i in 0..6 {
        let pat = L_CODES[digits[i + 1]];
        if parity[i] == 0 {
            bits.extend(std::iter::repeat_n(false, pat[0] as usize));
            bits.extend(std::iter::repeat_n(true, pat[1] as usize));
            bits.extend(std::iter::repeat_n(false, pat[2] as usize));
            bits.extend(std::iter::repeat_n(true, pat[3] as usize));
        } else {
            bits.extend(std::iter::repeat_n(false, pat[3] as usize));
            bits.extend(std::iter::repeat_n(true, pat[2] as usize));
            bits.extend(std::iter::repeat_n(false, pat[1] as usize));
            bits.extend(std::iter::repeat_n(true, pat[0] as usize));
        }
    }
    bits.extend([false, true, false, true, false]);
    for i in 0..6 {
        let pat = L_CODES[digits[i + 7]];
        bits.extend(std::iter::repeat_n(true, pat[0] as usize));
        bits.extend(std::iter::repeat_n(false, pat[1] as usize));
        bits.extend(std::iter::repeat_n(true, pat[2] as usize));
        bits.extend(std::iter::repeat_n(false, pat[3] as usize));
    }
    bits.extend([true, false, true]);
    bits.extend(std::iter::repeat_n(false, 10));

    let width = bits.len() as u32 * module_px;
    let mut img = GrayImage::new(width, height);
    for (i, &is_bar) in bits.iter().enumerate() {
        let val = if is_bar { 15u8 } else { 245u8 };
        for x in (i as u32 * module_px)..((i as u32 + 1) * module_px) {
            for y in 0..height {
                img.put_pixel(x, y, image::Luma([val]));
            }
        }
    }
    DynamicImage::ImageLuma8(img)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_ean13_and_ean8_check_digits() {
        assert!(validate_check_digit("5449000000996"));
        assert!(validate_check_digit("4006381333931"));
        assert!(validate_check_digit("3017620422003"));
        assert!(!validate_check_digit("5449000000995"));
        assert!(validate_check_digit("96385074"));
        assert!(!validate_check_digit("96385075"));
    }

    #[test]
    fn decodes_synthesized_ean13_images() {
        for code in ["5449000000996", "4006381333931", "8076800195057", "0049000050103"] {
            let img = synthesize_ean13_image(code, 3, 60);
            let decoded = decode_barcode_from_image(&img).expect("should decode barcode");
            assert_eq!(decoded.code, code);
        }
    }

    #[test]
    fn parses_eu_quantities() {
        assert_eq!(parse_quantity_and_unit("500 g"), (500.0, "g".into()));
        assert_eq!(parse_quantity_and_unit("1,5 L"), (1.5, "L".into()));
        assert_eq!(parse_quantity_and_unit("35,5 cl"), (355.0, "ml".into()));
        assert_eq!(parse_quantity_and_unit("6 x 33 cl"), (1980.0, "ml".into()));
        assert_eq!(parse_quantity_and_unit("12 eggs"), (12.0, "pcs".into()));
        assert_eq!(parse_manual_quantity("1,5"), Some(1.5));
        assert_eq!(parse_manual_quantity("355 ml"), Some(355.0));
        assert_eq!(format_qty(500.0), "500");
        assert_eq!(format_qty(1.5), "1.5");
    }

    #[test]
    fn decodes_shadowed_unevenly_lit_ean13() {
        let code = "5449000000996";
        let mut luma = synthesize_ean13_image(code, 3, 80).to_luma8();
        let (w, h) = luma.dimensions();
        for x in 0..w {
            let grad = (x as f32 / w as f32) * 120.0;
            for y in 0..h {
                let p = luma.get_pixel(x, y)[0] as f32;
                let lit = ((p * 0.5) + grad).clamp(0.0, 255.0) as u8;
                luma.put_pixel(x, y, image::Luma([lit]));
            }
        }
        let decoded = decode_barcode_from_image(&DynamicImage::ImageLuma8(luma))
            .expect("adaptive threshold should decode uneven lighting");
        assert_eq!(decoded.code, code);
    }
}
