use crate::domain::{FridgeZone, ItemCategory};
use crate::input::PRODUCE_QUICK_PICKS;
use crate::input::barcode::parse_quantity_and_unit;

#[derive(Debug, Clone, PartialEq)]
pub struct IdentifySuggestion {
    pub name: String,
    pub category: ItemCategory,
    pub zone: FridgeZone,
    pub default_quantity: f32,
    pub unit: String,
    pub shelf_days: i64,
    pub confidence: u32,
    pub note: String,
}

const IGNORED_LABELS: &[&str] = &[
    "food",
    "natural foods",
    "whole food",
    "superfood",
    "local food",
    "ingredient",
    "dish",
    "cuisine",
    "tableware",
    "dishware",
    "serveware",
    "plate",
    "bowl",
    "platter",
    "utensil",
    "kitchen",
    "countertop",
    "table",
    "wood",
    "plastic",
    "metal",
    "aluminum",
    "tin",
    "paper",
    "cardboard",
    "hand",
    "finger",
    "thumb",
    "skin",
    "nail",
    "person",
    "circle",
    "rectangle",
    "symbol",
    "font",
    "label",
    "logo",
    "packaging",
    "product",
    "staple food",
    "produce",
    "plant",
    "terrestrial plant",
    "flowering plant",
    "material",
    "liquid",
    "fluid",
    "bottle",
    "can",
    "jar",
    "glass",
    "cup",
    "drinkware",
    "container",
    "bag",
];

const BROAD_FALLBACKS: &[&str] = &["vegetable", "fruit", "drink", "beverage", "dairy"];

/// Turns ML Kit image labels (`"Label:0.91,..."`) + optional front-label OCR text
/// into ranked Crisper suggestions with category, zone, shelf life, and any printed quantity.
pub fn build_identify_suggestions(
    labels_csv: &str,
    ocr_text: &str,
    max_results: usize,
) -> Vec<IdentifySuggestion> {
    let parsed_labels: Vec<(String, f32)> = labels_csv
        .split(',')
        .filter_map(|entry| {
            let (name, conf) = entry.rsplit_once(':')?;
            let clean = name.trim();
            let score = conf.trim().parse::<f32>().ok()?;
            if clean.is_empty() {
                return None;
            }
            Some((clean.to_string(), score))
        })
        .collect();

    // Detect any explicit quantity printed on front of package (e.g. "35,5 cl", "500 g", "1,5 L")
    let (ocr_qty, ocr_unit) = parse_quantity_and_unit(ocr_text);
    let has_ocr_qty = (ocr_qty - 1.0).abs() > 0.01 && ocr_unit != "pcs";

    // Infer best overall category hint from ALL labels (even generic ones like Bottle/Can/Drink)
    let category_hint = infer_category_from_labels(&parsed_labels, ocr_text);

    // Pick specific labels first, keeping broad labels ("Vegetable", "Fruit") only as backup
    let mut specific: Vec<(String, f32)> = Vec::new();
    let mut broad: Vec<(String, f32)> = Vec::new();
    for (label, conf) in parsed_labels {
        let low = label.to_ascii_lowercase();
        if IGNORED_LABELS.contains(&low.as_str()) {
            continue;
        }
        if BROAD_FALLBACKS.contains(&low.as_str()) {
            broad.push((label, conf));
        } else {
            specific.push((label, conf));
        }
    }

    specific.sort_by(|a, b| b.1.total_cmp(&a.1));
    broad.sort_by(|a, b| b.1.total_cmp(&a.1));

    let mut out: Vec<IdentifySuggestion> = Vec::new();

    // 1. Add specific ML Kit label suggestions (matched to produce presets when possible)
    for (label, conf) in specific.into_iter().chain(broad.into_iter()) {
        if out.len() >= max_results {
            break;
        }
        let low = label.to_ascii_lowercase();
        let pct = (conf * 100.0).round().clamp(10.0, 99.0) as u32;

        if let Some(preset) = match_produce_preset(&low) {
            if !out.iter().any(|s| s.name == preset.name) {
                out.push(IdentifySuggestion {
                    name: preset.name.to_string(),
                    category: preset.category,
                    zone: preset.zone,
                    default_quantity: if has_ocr_qty { ocr_qty } else { 1.0 },
                    unit: if has_ocr_qty {
                        ocr_unit.clone()
                    } else {
                        preset.unit.to_string()
                    },
                    shelf_days: preset.shelf_days,
                    confidence: pct,
                    note: format!("Matched visual label: {label}"),
                });
            }
            continue;
        }

        let cat = category_for_label(&low).unwrap_or(category_hint);
        let unit = if has_ocr_qty {
            ocr_unit.clone()
        } else {
            default_unit_for_category(cat).to_string()
        };
        if !out.iter().any(|s| s.name.eq_ignore_ascii_case(&label)) {
            out.push(IdentifySuggestion {
                name: label.clone(),
                category: cat,
                zone: cat.default_zone(),
                default_quantity: if has_ocr_qty { ocr_qty } else { 1.0 },
                unit,
                shelf_days: cat.default_shelf_life_days(),
                confidence: pct,
                note: format!("Visual label · {}", cat.label()),
            });
        }
    }

    // 2. If front-label OCR read a usable product title (useful for 404 packaged items),
    //    put it right at the top as a suggestion with the inferred category & quantity!
    if let Some(ocr_name) = extract_front_label_title(ocr_text) {
        let already = out.iter().any(|s| s.name.eq_ignore_ascii_case(&ocr_name));
        if !already {
            out.insert(
                0,
                IdentifySuggestion {
                    name: ocr_name,
                    category: category_hint,
                    zone: category_hint.default_zone(),
                    default_quantity: if has_ocr_qty { ocr_qty } else { 1.0 },
                    unit: if has_ocr_qty {
                        ocr_unit
                    } else {
                        default_unit_for_category(category_hint).to_string()
                    },
                    shelf_days: category_hint.default_shelf_life_days(),
                    confidence: 80,
                    note: format!("From front label · {}", category_hint.label()),
                },
            );
            out.truncate(max_results);
        }
    }

    out
}

fn match_produce_preset(low: &str) -> Option<&'static crate::input::ProducePreset> {
    PRODUCE_QUICK_PICKS.iter().find(|p| {
        let pname = p.name.to_ascii_lowercase();
        pname == low
            || pname.contains(low)
            || (low.contains("tomato") && pname.contains("tomato"))
            || (low.contains("pepper") && pname.contains("pepper"))
            || (low.contains("mushroom") && pname.contains("mushroom"))
            || (low.contains("spinach") && pname.contains("spinach"))
            || (low.contains("basil") && pname.contains("basil"))
            || (low.contains("strawberry") && pname.contains("strawberr"))
    })
}

fn category_for_label(low: &str) -> Option<ItemCategory> {
    if [
        "beer", "lager", "ale", "wine", "drink", "beverage", "juice", "soda", "coffee", "tea",
        "smoothie", "soft drink", "water", "bottle", "can",
    ]
    .iter()
    .any(|k| low.contains(k))
    {
        Some(ItemCategory::Drinks)
    } else if ["milk", "yogurt", "yoghurt", "cheese", "butter", "cream", "dairy"]
        .iter()
        .any(|k| low.contains(k))
    {
        Some(ItemCategory::Dairy)
    } else if ["egg"].iter().any(|k| low.contains(k)) {
        Some(ItemCategory::Eggs)
    } else if [
        "meat", "chicken", "poultry", "beef", "pork", "fish", "seafood", "salmon", "sausage",
        "ham", "bacon", "steak",
    ]
    .iter()
    .any(|k| low.contains(k))
    {
        Some(ItemCategory::MeatFish)
    } else if [
        "bread", "baguette", "croissant", "pastry", "bakery", "bun", "roll", "muffin", "cake",
    ]
    .iter()
    .any(|k| low.contains(k))
    {
        Some(ItemCategory::Bakery)
    } else if ["sauce", "ketchup", "mustard", "mayo", "oil", "vinegar", "jam", "honey"]
        .iter()
        .any(|k| low.contains(k))
    {
        Some(ItemCategory::Condiments)
    } else if ["pasta", "rice", "cereal", "noodle", "grain", "flour"]
        .iter()
        .any(|k| low.contains(k))
    {
        Some(ItemCategory::GrainsDry)
    } else if [
        "vegetable", "fruit", "broccoli", "tomato", "carrot", "apple", "banana", "orange", "lemon",
        "lime", "berry", "strawberr", "blueberr", "grape", "pear", "peach", "avocado", "onion",
        "garlic", "potato", "cucumber", "lettuce", "spinach", "pepper", "zucchini", "mushroom",
        "cabbage", "salad", "herb", "celery", "corn", "melon", "pineapple", "mango",
    ]
    .iter()
    .any(|k| low.contains(k))
    {
        Some(ItemCategory::Produce)
    } else {
        None
    }
}

fn infer_category_from_labels(labels: &[(String, f32)], ocr_text: &str) -> ItemCategory {
    let mut best: Option<(f32, ItemCategory)> = None;
    for (label, conf) in labels {
        let low = label.to_ascii_lowercase();
        if let Some(cat) = category_for_label(&low)
            && best.is_none_or(|(b, _)| *conf > b)
        {
            best = Some((*conf, cat));
        }
    }
    if let Some((_, cat)) = best {
        return cat;
    }
    let low_ocr = ocr_text.to_ascii_lowercase();
    category_for_label(&low_ocr).unwrap_or(ItemCategory::Produce)
}

fn default_unit_for_category(cat: ItemCategory) -> &'static str {
    match cat {
        ItemCategory::Drinks => "ml",
        ItemCategory::Dairy => "g",
        ItemCategory::Produce => "pcs",
        ItemCategory::Eggs => "pcs",
        ItemCategory::MeatFish => "g",
        ItemCategory::Bakery => "pcs",
        ItemCategory::Condiments => "ml",
        ItemCategory::GrainsDry => "g",
        _ => "pcs",
    }
}

/// Extracts the cleanest short product name line from front-of-pack OCR text.
fn extract_front_label_title(ocr_text: &str) -> Option<String> {
    let noise = [
        "alc", "vol", "kcal", "ingredients", "best before", "exp", "tht", "dlc", "ddm",
        "net ", "www.", "http", "brewed", "imported", "keep refrigerated", "conserver",
        "ten minste", "bewaren", "lot ",
    ];

    ocr_text
        .lines()
        .map(|l| l.trim())
        .filter(|l| {
            let len = l.chars().count();
            let alpha = l.chars().filter(|c| c.is_alphabetic()).count();
            let low = l.to_ascii_lowercase();
            (3..=34).contains(&len)
                && alpha >= 3
                && alpha * 2 >= len
                && !noise.iter().any(|n| low.contains(n))
        })
        .max_by_key(|l| l.chars().filter(|c| c.is_alphabetic()).count())
        .map(|l| l.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_specific_produce_label_over_generic_food() {
        let out = build_identify_suggestions("Food:0.96,Vegetable:0.90,Broccoli:0.84,Hand:0.70", "", 4);
        assert_eq!(out[0].name, "Broccoli");
        assert_eq!(out[0].category, ItemCategory::Produce);
        assert_eq!(out[0].unit, "head");
        assert_eq!(out[0].shelf_days, 6);
        assert!(out.iter().all(|s| s.name != "Food" && s.name != "Hand"));
    }

    #[test]
    fn combines_front_label_ocr_and_labels_for_404_fallback() {
        let out = build_identify_suggestions(
            "Bottle:0.88,Beer:0.82,Drink:0.90",
            "STELLA ARTOIS\n35,5 cl\n5.0% alc/vol",
            4,
        );
        assert_eq!(out[0].name, "STELLA ARTOIS");
        assert_eq!(out[0].category, ItemCategory::Drinks);
        assert_eq!(out[0].default_quantity, 355.0);
        assert_eq!(out[0].unit, "ml");
    }
}
