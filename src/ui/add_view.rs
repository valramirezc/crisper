use crate::domain::{FridgeItem, FridgeZone, ItemCategory, ItemSource};
use crate::input::barcode::{format_qty, lookup_barcode_with_keys, parse_manual_quantity};
use crate::input::{PRODUCE_QUICK_PICKS, validate_check_digit};
use crate::platform::{
    BarcodeScanEvent, is_android, open_numeric_date_picker, run_on_tokio, start_expiry_date_scan,
    start_live_barcode_scan, start_quick_scan, wait_for_barcode_scan, wait_for_picked_date,
};
use crate::storage::CachedProduct;
use crate::ui::app::{ActiveTab, use_app_state};
use crate::ui::prelude::*;
use chrono::{Duration, NaiveDate};

#[derive(Clone, Copy, PartialEq, Eq)]
enum AddMode {
    Manual,
    Barcode,
}

#[component]
pub fn AddView() -> Element {
    let mut state = use_app_state();
    let today = state.today;

    let mut mode = use_signal(|| AddMode::Manual);
    let mut name = use_signal(String::new);
    let mut brand = use_signal(String::new);
    let mut barcode_field = use_signal(String::new);
    let mut category = use_signal(|| ItemCategory::Produce);
    let mut zone = use_signal(|| FridgeZone::Crisper);
    let mut qty = use_signal(|| "1".to_string());
    let mut unit = use_signal(|| "pcs".to_string());
    let mut expires_str = use_signal(|| (today + Duration::days(6)).format("%Y-%m-%d").to_string());
    let mut notes = use_signal(String::new);
    let mut source = use_signal(|| ItemSource::Manual);

    let mut date_locked_by_scan = use_signal(|| false);
    let mut scan_status = use_signal(|| Option::<String>::None);
    let mut scanning = use_signal(|| false);
    let mut looking_up = use_signal(|| false);

    let current_mode = *mode.read();

    let mut apply_product = move |p: &CachedProduct| {
        name.set(p.name.clone());
        brand.set(p.brand.clone().unwrap_or_default());
        barcode_field.set(p.barcode.clone());
        category.set(p.category);
        zone.set(p.category.default_zone());
        qty.set(format_qty(p.default_quantity));
        unit.set(p.unit.clone());
        if !*date_locked_by_scan.read() {
            expires_str.set(
                (today + Duration::days(p.default_shelf_days))
                    .format("%Y-%m-%d")
                    .to_string(),
            );
        }
        source.set(ItemSource::Barcode);
    };

    let run_barcode_lookup: Callback<String> = use_callback(move |code: String| {
        let clean = code.trim().to_string();
        if clean.is_empty() {
            scan_status.set(Some("Enter or scan a barcode first.".to_string()));
            return;
        }
        let valid = validate_check_digit(&clean);

        // 1. Fast offline SQLite cache
        let cached = {
            let db_arc = state.db.read().clone();
            let db = db_arc.lock().unwrap();
            db.lookup_barcode(&clean).ok().flatten()
        };
        if let Some(p) = cached {
            apply_product(&p);
            scan_status.set(Some(format!(
                "Found locally: {} ({}) — review details and save.",
                p.name, p.source
            )));
            return;
        }

        // 2. Online multi-source lookup (OFF -> UPCitemdb -> EAN-Search -> Barcode Lookup)
        looking_up.set(true);
        let check_note = if valid { "valid checksum" } else { "custom code" };
        scan_status.set(Some(format!(
            "Not in local cache ({check_note}). Checking barcode databases..."
        )));
        let db_arc = state.db.read().clone();
        let api_keys = {
            let db = db_arc.lock().unwrap();
            db.load_barcode_api_keys().unwrap_or_default()
        };
        let clean_for_lookup = clean.clone();
        spawn(async move {
            match run_on_tokio(async move {
                lookup_barcode_with_keys(&clean_for_lookup, &api_keys).await
            })
            .await
            {
                Ok(Some(prod)) => {
                    {
                        let db = db_arc.lock().unwrap();
                        let _ = db.upsert_barcode_product(&prod);
                    }
                    name.set(prod.name.clone());
                    brand.set(prod.brand.clone().unwrap_or_default());
                    barcode_field.set(prod.barcode.clone());
                    category.set(prod.category);
                    zone.set(prod.category.default_zone());
                    qty.set(format_qty(prod.default_quantity));
                    unit.set(prod.unit.clone());
                    // Never overwrite a real expiration date the user already scanned!
                    if !*date_locked_by_scan.read() {
                        expires_str.set(
                            (today + Duration::days(prod.default_shelf_days))
                                .format("%Y-%m-%d")
                                .to_string(),
                        );
                    }
                    source.set(ItemSource::Barcode);
                    scan_status.set(Some(format!(
                        "Found ({}): {} (cached offline).",
                        prod.source, prod.name
                    )));
                }
                Ok(None) => {
                    barcode_field.set(clean.clone());
                    source.set(ItemSource::Barcode);
                    scan_status.set(Some(
                        "Barcode not found online. Fill the product name below — it will be saved locally for next time!"
                            .to_string(),
                    ));
                }
                Err(_) => {
                    barcode_field.set(clean.clone());
                    source.set(ItemSource::Barcode);
                    scan_status.set(Some(
                        "Offline or lookup unavailable. Enter the name below and Crisper will cache this barcode locally."
                            .to_string(),
                    ));
                }
            }
            looking_up.set(false);
        });
    });

    let launch_quick_scan: Callback<()> = use_callback(move |()| {
        if *scanning.read() {
            return;
        }
        date_locked_by_scan.set(false);
        mode.set(AddMode::Barcode);
        source.set(ItemSource::Barcode);
        if start_quick_scan() {
            scanning.set(true);
            scan_status.set(Some(
                "Quick Scan open — barcode first, then expiry date...".to_string(),
            ));
            // Waiter 1: barcode arrives mid-session -> immediately look up product in background!
            spawn(async move {
                match wait_for_barcode_scan().await {
                    BarcodeScanEvent::Found(code) => {
                        barcode_field.set(code.clone());
                        source.set(ItemSource::Barcode);
                        run_barcode_lookup.call(code);
                    }
                    BarcodeScanEvent::Cancelled => {}
                }
            });
            // Waiter 2: expiry date OCR finishes session and closes camera
            spawn(async move {
                if let Some(picked) = wait_for_picked_date().await {
                    date_locked_by_scan.set(true);
                    expires_str.set(picked);
                }
                scanning.set(false);
            });
        } else {
            scan_status.set(Some(
                "Quick Scan is available on Android.".to_string(),
            ));
        }
    });

    let open_camera_scanner = move |_| {
        if *scanning.read() {
            return;
        }
        if start_live_barcode_scan() {
            scanning.set(true);
            scan_status.set(Some("Camera open — point at the barcode...".to_string()));
            spawn(async move {
                let ev = wait_for_barcode_scan().await;
                scanning.set(false);
                match ev {
                    BarcodeScanEvent::Found(code) => {
                        barcode_field.set(code.clone());
                        source.set(ItemSource::Barcode);
                        scan_status.set(Some(format!("Scanned: {code} — looking up...")));
                        run_barcode_lookup.call(code);
                    }
                    BarcodeScanEvent::Cancelled => {
                        scan_status.set(Some("Scan cancelled.".to_string()));
                    }
                }
            });
        } else {
            scan_status.set(Some(
                "Live camera scanning is available on Android. Type the barcode digits below."
                    .to_string(),
            ));
        }
    };

    let open_expiry_keypad = move |_| {
        let current = expires_str.read().clone();
        if open_numeric_date_picker(&current) {
            spawn(async move {
                if let Some(picked) = wait_for_picked_date().await {
                    date_locked_by_scan.set(true);
                    expires_str.set(picked);
                }
            });
        }
    };

    let mut save_item = move |scan_next: bool| {
        let clean_name = name.read().trim().to_string();
        if clean_name.is_empty() {
            state.notify("Please enter a product name first");
            return;
        }
        let cat = *category.read();
        let zn = *zone.read();
        let q = parse_manual_quantity(&qty.read()).unwrap_or(1.0).max(0.1);
        let u = {
            let raw = unit.read().trim().to_string();
            if raw.is_empty() { "pcs".to_string() } else { raw }
        };
        let exp = NaiveDate::parse_from_str(expires_str.read().trim(), "%Y-%m-%d")
            .unwrap_or(today + Duration::days(cat.default_shelf_life_days()));
        let src = *source.read();
        let bc = barcode_field.read().trim().to_string();
        let br = brand.read().trim().to_string();

        let mut item = FridgeItem::new(clean_name.clone(), cat, zn, q, u.clone(), today, exp, src);
        item.brand = if br.is_empty() { None } else { Some(br.clone()) };
        item.barcode = if bc.is_empty() { None } else { Some(bc.clone()) };
        item.notes = notes.read().trim().to_string();

        if !bc.is_empty() {
            let shelf_days = (exp - today).num_days().max(1);
            let cached = CachedProduct {
                barcode: bc,
                name: clean_name,
                brand: if br.is_empty() { None } else { Some(br) },
                category: cat,
                default_quantity: q,
                unit: u,
                default_shelf_days: shelf_days,
                source: "user_saved".to_string(),
            };
            let db_arc = state.db.read().clone();
            let db = db_arc.lock().unwrap();
            let _ = db.upsert_barcode_product(&cached);
        }

        state.add_item(item);
        name.set(String::new());
        brand.set(String::new());
        barcode_field.set(String::new());
        qty.set("1".to_string());
        notes.set(String::new());
        date_locked_by_scan.set(false);
        scan_status.set(None);

        if scan_next {
            launch_quick_scan.call(());
        } else {
            state.tab.set(ActiveTab::Fridge);
        }
    };

    rsx! {
        if is_android() {
            div { class: "card",
                div { class: "section-header",
                    div {
                        div { class: "section-title", "Quick Scan" }
                        div { class: "muted", "One camera session: barcode first, then expiry date." }
                    }
                    button {
                        class: "btn btn-primary",
                        onclick: move |_| launch_quick_scan.call(()),
                        if *scanning.read() { "Scanning..." } else { "Quick Scan" }
                    }
                }
            }
        }

        div { class: "seg-tabs",
            button {
                class: if current_mode == AddMode::Manual { "seg-tab seg-tab-active" } else { "seg-tab" },
                onclick: move |_| {
                    mode.set(AddMode::Manual);
                    source.set(ItemSource::Manual);
                },
                "Manual / Produce"
            }
            button {
                class: if current_mode == AddMode::Barcode { "seg-tab seg-tab-active" } else { "seg-tab" },
                onclick: move |_| {
                    mode.set(AddMode::Barcode);
                    source.set(ItemSource::Barcode);
                },
                "Barcode Scan"
            }
        }

        match current_mode {
            AddMode::Manual => rsx! {
                div { class: "card",
                    div { class: "section-title", "Quick-Pick Fresh Vegetables & Produce" }
                    div { class: "muted", "Tap any item to auto-fill category, shelf zone, unit, and typical shelf life." }
                    div { class: "pill-row",
                        for preset in PRODUCE_QUICK_PICKS {
                            button {
                                key: "{preset.name}",
                                class: "pill",
                                onclick: move |_| {
                                    name.set(preset.name.to_string());
                                    brand.set(String::new());
                                    barcode_field.set(String::new());
                                    category.set(preset.category);
                                    zone.set(preset.zone);
                                    qty.set(format_qty(preset.default_qty));
                                    unit.set(preset.unit.to_string());
                                    date_locked_by_scan.set(false);
                                    expires_str.set(
                                        (today + Duration::days(preset.shelf_days))
                                            .format("%Y-%m-%d")
                                            .to_string(),
                                    );
                                    source.set(ItemSource::Manual);
                                },
                                "{preset.name}"
                            }
                        }
                    }
                }
            },
            AddMode::Barcode => rsx! {
                div { class: "card",
                    div { class: "section-title", "Live Barcode Scanner" }
                    div { class: "muted", "Scans EAN-13, UPC-A, and EAN-8 live in pure Rust. Checks local SQLite cache first, then online databases." }
                    div { class: "item-actions",
                        button {
                            class: "btn btn-primary",
                            onclick: open_camera_scanner,
                            if *scanning.read() { "Scanning..." } else { "Scan Barcode Only" }
                        }
                    }
                    div { class: "form-row",
                        div { class: "field-col",
                            label { class: "field-label", "Or Type EAN / UPC Code" }
                            input {
                                class: "input",
                                r#type: "tel",
                                inputmode: "numeric",
                                placeholder: "e.g. 5449000000996",
                                value: "{barcode_field}",
                                oninput: move |e| barcode_field.set(e.value()),
                            }
                        }
                        button {
                            class: "btn",
                            onclick: move |_| {
                                let code = barcode_field.read().clone();
                                run_barcode_lookup.call(code);
                            },
                            if *looking_up.read() { "Looking up..." } else { "Lookup" }
                        }
                    }
                    if let Some(status) = scan_status.read().clone() {
                        div { class: "reason-chip", "{status}" }
                    }
                }
            },
        }

        // Main Item Form
        div { class: "card",
            div { class: "section-title", "Product Details" }
            div { class: "form-row",
                div { class: "field-col",
                    label { class: "field-label", "Product Name *" }
                    input {
                        class: "input",
                        r#type: "text",
                        placeholder: "e.g. Organic Baby Spinach",
                        value: "{name}",
                        oninput: move |e| name.set(e.value()),
                    }
                }
                div { class: "field-col",
                    label { class: "field-label", "Brand (Optional)" }
                    input {
                        class: "input",
                        r#type: "text",
                        placeholder: "e.g. Farmstead",
                        value: "{brand}",
                        oninput: move |e| brand.set(e.value()),
                    }
                }
            }

            div { class: "form-row",
                div { class: "field-col",
                    label { class: "field-label", "Quantity" }
                    input {
                        class: "input",
                        r#type: "text",
                        inputmode: "decimal",
                        value: "{qty}",
                        oninput: move |e| qty.set(e.value()),
                        onchange: move |e| qty.set(e.value()),
                    }
                }
                div { class: "field-col",
                    label { class: "field-label", "Unit" }
                    input {
                        class: "input",
                        r#type: "text",
                        placeholder: "pcs, g, L, bag",
                        value: "{unit}",
                        oninput: move |e| unit.set(e.value()),
                    }
                }
            }

            div { class: "field-col",
                label { class: "field-label", "Expires (YYYY-MM-DD)" }
                div { class: "form-row",
                    div { class: "field-col",
                        if is_android() {
                            button {
                                class: "input",
                                style: "text-align: left; font-weight: 600;",
                                onclick: open_expiry_keypad,
                                "{expires_str}"
                            }
                        } else {
                            input {
                                class: "input",
                                r#type: "tel",
                                inputmode: "numeric",
                                value: "{expires_str}",
                                oninput: move |e| expires_str.set(e.value()),
                            }
                        }
                    }
                    if is_android() {
                        button {
                            class: "btn btn-primary",
                            onclick: move |_| {
                                if start_expiry_date_scan() {
                                    spawn(async move {
                                        if let Some(picked) = wait_for_picked_date().await {
                                            date_locked_by_scan.set(true);
                                            expires_str.set(picked);
                                        }
                                    });
                                }
                            },
                            "Scan Date"
                        }
                    }
                }
            }

            div { class: "field-col",
                label { class: "field-label", "Quick Expiration Date" }
                div { class: "pill-row",
                    for (lbl, d) in [("Tomorrow", 1i64), ("+3d", 3), ("+5d", 5), ("+7d", 7), ("+14d", 14), ("+30d", 30)] {
                        button {
                            class: "pill",
                            onclick: move |_| {
                                date_locked_by_scan.set(true);
                                expires_str.set((today + Duration::days(d)).format("%Y-%m-%d").to_string());
                            },
                            "{lbl}"
                        }
                    }
                }
            }

            div { class: "field-col",
                label { class: "field-label", "Category" }
                div { class: "pill-row",
                    for c in ItemCategory::ALL {
                        button {
                            key: "{c.as_str()}",
                            class: if *category.read() == *c { "pill pill-active" } else { "pill" },
                            onclick: {
                                let c = *c;
                                move |_| {
                                    category.set(c);
                                    zone.set(c.default_zone());
                                }
                            },
                            "{c.label()}"
                        }
                    }
                }
            }

            div { class: "field-col",
                label { class: "field-label", "Fridge Zone" }
                div { class: "pill-row",
                    for z in FridgeZone::ALL {
                        button {
                            key: "{z.as_str()}",
                            class: if *zone.read() == *z { "pill pill-active" } else { "pill" },
                            onclick: {
                                let z = *z;
                                move |_| zone.set(z)
                            },
                            "{z.label()}"
                        }
                    }
                }
            }

            div { class: "field-col",
                label { class: "field-label", "Notes" }
                input {
                    class: "input",
                    r#type: "text",
                    placeholder: "Optional note (e.g. half used, back left shelf)",
                    value: "{notes}",
                    oninput: move |e| notes.set(e.value()),
                }
            }

            div { class: "item-actions",
                button {
                    class: "btn btn-primary",
                    onclick: move |_| save_item(false),
                    "Save to Fridge"
                }
                if is_android() {
                    button {
                        class: "btn",
                        onclick: move |_| save_item(true),
                        "Save & Scan Next"
                    }
                }
            }
        }
    }
}
