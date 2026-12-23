# Crisper

A blazingly fast, **zero-JavaScript, zero-WebView** fridge inventory, waste-prevention, and recipe decision app written in **Rust** using **Dioxus Native 0.8** (`dioxus-native` + Blitz / Stylo / Taffy / Parley / Vello GPU via `wgpu`).

## Features

1. **Urgency-First Fridge Inventory**
   - Automatically sorts every item by days until expiration (Expired → Use Now → Soon → Upcoming → Fresh).
   - Displays exact expiration date (`YYYY-MM-DD`), relative countdown badge, shelf-life progress bar, zone/shelf, category, quantity, and opened status.
   - Instant search, zone filter pills (`Top`, `Middle`, `Crisper`, `Door`, `Freezer`, `Pantry`), category filters, and urgent-only toggle.
   - One-tap actions: **Used It**, **− Use Some**, **Mark Opened** (auto-shortens remaining shelf life), inline **Edit** (`+1d` / `+3d` / `+7d` & zone switches), and **Wasted** (tracks save rate!).

2. **Expiration Notifications**
   - Configurable lead window (`2`–`7` days before expiry), critical threshold, daily digest hour, and auto-shorten-on-open rule.
   - Persisted acknowledge & snooze state in SQLite so reminders never spam.
   - `build_os_notifications` generates OS-ready trigger plans handed to `AlarmManager` (Android) and `UNUserNotificationCenter` (iOS) via `src/platform/mod.rs`.

3. **Three Ways to Add Products**
   - **Manual / Fresh Vegetables**: Fast entry form with quick-pick produce chips that auto-fill category, zone, unit, and typical shelf life.
   - **Barcode Scanner**: Pure-Rust multi-scanline **EAN-13 / UPC-A / EAN-8** decoder (`src/input/barcode.rs`) with check-digit validation, local SQLite cache, and optional **Open Food Facts** lookup (`reqwest` + `rustls`, cached offline automatically).
   - **Photo Recognition**: Pure-Rust offline visual prototype matcher (`src/input/vision.rs`, center-weighted HSV/spatial cues, <15 ms) returning ranked top-K candidates so you always confirm before saving.

4. **Recipe Decision Model & Smart Grocery List**
   - Starts with a starter list of **My Recipes** (fully editable — add/remove your own recipes) and learns a personal taste profile (cuisines, tags, ingredients, prep times).
   - **Not limited to known recipes**: combines your known list with an extended discovery catalog and a **dynamic Pantry-Rescue Composer** that invents meals from expiring items.
   - **Explainable Multi-Criteria Decision Model** (`src/engine/decision_model.rs`): scores Urgency Rescue, Fridge Coverage, Taste Affinity, Discovery Bonus, Quick-Meal Bonus, Missing-Item Penalty, and Shared-Ingredient Synergy — with online EMA weight adaptation whenever you tap **Cooked It**, **Like**, **Save Recipe**, or **Skip**.
   - **Smart Grocery List Optimizer** (`src/engine/grocery.rs`): recommends missing supermarket items ranked by how many suggested recipes they unlock and expiring fridge items they rescue. Grouped by aisle, with one-tap **Move Checked to Fridge**.

## Architecture (Zero JS, Zero WebView)

- **Renderer**: `dioxus-native` `0.8.0-alpha.4` → Blitz DOM + Stylo CSS + Taffy layout + Parley text + Vello GPU (`wgpu` over Vulkan / Metal).
- **Database**: Embedded SQLite via `rusqlite` (`bundled` feature, WAL mode, indexed queries).
- **Mobile entry points**:
  - Android: `android_main` in [src/lib.rs](src/lib.rs) + hardware back button handling (`use_back_button`) + companion [mobile/android/CrisperBridge.kt](mobile/android/CrisperBridge.kt).
  - iOS: `main` in [src/main.rs](src/main.rs) + companion [mobile/ios/CrisperBridge.swift](mobile/ios/CrisperBridge.swift).

## Running & Building

```bash
# Run unit tests (domain, SQLite, EAN-13 decoder, vision, notifications, decision model, grocery optimizer)
cargo test --offline

# Run desktop preview (native WGPU window, zero WebView)
cargo run --release

# Verify no WebView / JS engine crates in dependency tree
cargo tree | grep -iE 'webview|webkit|wry|tao|v8|quickjs|boa|deno|node|js-sys'

# Android (requires Android SDK + NDK + rustup target aarch64-linux-android + dx)
dx serve --platform android

# iOS (requires macOS + Xcode + rustup target aarch64-apple-ios / aarch64-apple-ios-sim + dx)
dx serve --platform ios
```
