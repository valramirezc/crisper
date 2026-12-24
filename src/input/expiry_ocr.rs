use chrono::{Datelike, NaiveDate};

/// Parses raw OCR text (from Android ML Kit or iOS Vision) and returns the most likely
/// expiration date. Handles EU/Belgian numeric formats, EN/FR/NL month names, MM/YYYY,
/// dot-matrix inkjet typos, and keyword scoring (EXP/THT/DLC vs PRD/FAB).
pub fn parse_expiry_date(raw_text: &str, today: NaiveDate) -> Option<NaiveDate> {
    let mut best: Option<(i32, NaiveDate)> = None;

    for raw_line in raw_text.lines() {
        let line = fold_accents(raw_line).to_ascii_lowercase();
        let line_bonus = keyword_score(&line);

        for (score_bias, date) in extract_dates_from_line(&line, today) {
            let mut score = line_bonus + score_bias;

            // Sanity year window
            if date.year() < today.year() - 1 || date.year() > today.year() + 12 {
                continue;
            }

            let days = (date - today).num_days();
            if days >= 0 && days <= 365 * 5 {
                score += 25;
            } else if days > 365 * 5 {
                score += 10;
            } else if days >= -120 {
                // Slightly past (e.g. expired milk), keep possible if it's the only date
                score -= 10;
            } else {
                // Very old date -> likely production/founding date
                score -= 35;
            }

            if best.is_none_or(|(b_score, _)| score > b_score) {
                best = Some((score, date));
            }
        }
    }

    best.filter(|(score, _)| *score >= 0).map(|(_, d)| d)
}

fn fold_accents(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
            'à' | 'â' | 'ä' | 'À' | 'Â' | 'Ä' => 'a',
            'î' | 'ï' | 'Î' | 'Ï' => 'i',
            'ô' | 'ö' | 'Ô' | 'Ö' => 'o',
            'ù' | 'û' | 'ü' | 'Ù' | 'Û' | 'Ü' => 'u',
            'ç' | 'Ç' => 'c',
            _ => c,
        })
        .collect()
}

fn keyword_score(line: &str) -> i32 {
    let mut score = 0;
    let expiry_words = [
        "exp", "bbe", "bb ", "bb:", "bb.", "tht", "dlc", "ddm", "use by", "use-by",
        "best before", "ten minste", "te gebruiken", "houdbaar", "verval",
        "consommer", "mindestens", "haltbar", "a cons", "dp ", "ed ",
    ];
    let prod_words = [
        "prd", "prod", "mfg", "pkg", "fab", "packed", "geproduceerd", "emball", "lot ",
    ];
    if expiry_words.iter().any(|k| line.contains(k)) {
        score += 50;
    }
    if prod_words.iter().any(|k| line.contains(k)) && !line.contains("exp") && !line.contains("tht") && !line.contains("dlc") {
        score -= 40;
    }
    score
}

fn normalize_digit_token(tok: &str) -> String {
    tok.chars()
        .map(|c| match c {
            'o' => '0',
            'i' | 'l' | '|' => '1',
            'z' => '2',
            's' => '5',
            'b' => '8',
            other => other,
        })
        .collect()
}

fn parse_month_name(tok: &str) -> Option<u32> {
    let clean: String = tok.chars().filter(|c| c.is_ascii_alphabetic()).collect();
    match clean.as_str() {
        "jan" | "janv" | "januari" | "janvier" | "january" => Some(1),
        "feb" | "fev" | "fevr" | "februari" | "fevrier" | "february" => Some(2),
        "mar" | "mrt" | "maa" | "mars" | "maart" | "march" => Some(3),
        "apr" | "avr" | "april" | "avril" => Some(4),
        "may" | "mei" | "mai" => Some(5),
        "jun" | "juni" | "juin" | "june" => Some(6),
        "jul" | "juli" | "juil" | "juillet" | "july" => Some(7),
        "aug" | "aou" | "aout" | "augustus" | "august" => Some(8),
        "sep" | "sept" | "september" | "septembre" => Some(9),
        "oct" | "okt" | "oktober" | "octobre" | "october" => Some(10),
        "nov" | "november" | "novembre" => Some(11),
        "dec" | "december" | "decembre" => Some(12),
        _ => None,
    }
}

fn normalize_year(y: i32) -> Option<i32> {
    if (2020..=2045).contains(&y) {
        Some(y)
    } else if (20..=45).contains(&y) {
        Some(2000 + y)
    } else {
        None
    }
}

fn last_day_of_month(year: i32, month: u32) -> Option<NaiveDate> {
    let (ny, nm) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    NaiveDate::from_ymd_opt(ny, nm, 1)?.pred_opt()
}

/// Splits a line into alphanumeric tokens while preserving whether a separator was `:`.
/// This prevents times like `14:22` or `12:30:05` from ever looking like dates.
fn tokenize(line: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut after_colon = false;

    for ch in line.chars() {
        if ch.is_ascii_alphanumeric() || ch == '|' {
            cur.push(ch);
        } else {
            if !cur.is_empty() {
                out.push((std::mem::take(&mut cur), after_colon));
            }
            if ch == ':' {
                after_colon = true;
            } else if ch == '/' || ch == '.' || ch == '-' || ch.is_whitespace() {
                // Only keep after_colon if we're directly following a colon
                after_colon = false;
            }
        }
    }
    if !cur.is_empty() {
        out.push((cur, after_colon));
    }
    out
}

fn digits_of(tok: &str) -> Option<u32> {
    let norm = normalize_digit_token(tok);
    if !norm.is_empty() && norm.chars().all(|c| c.is_ascii_digit()) {
        norm.parse::<u32>().ok()
    } else {
        None
    }
}

fn extract_dates_from_line(line: &str, today: NaiveDate) -> Vec<(i32, NaiveDate)> {
    let mut results = Vec::new();
    let toks = tokenize(line);
    let n = toks.len();

    // Also ignore simple HH:MM patterns when checking numeric pairs
    let is_time_pair = |i: usize| -> bool {
        (i + 1 < n && toks[i + 1].1) || toks[i].1
    };

    let mut i = 0;
    while i < n {
        // 1. Three-token numeric date: DD/MM/YYYY, DD.MM.YY, YYYY-MM-DD
        if i + 2 < n && !is_time_pair(i) && !toks[i + 2].1 {
            if let (Some(a), Some(b), Some(c)) = (
                digits_of(&toks[i].0),
                digits_of(&toks[i + 1].0),
                digits_of(&toks[i + 2].0),
            ) {
                let len_a = toks[i].0.len();
                let len_c = toks[i + 2].0.len();

                // YYYY-MM-DD
                if len_a == 4 && b <= 12 && c <= 31 {
                    if let Some(d) = NaiveDate::from_ymd_opt(a as i32, b, c) {
                        results.push((25, d));
                        i += 3;
                        continue;
                    }
                }
                // DD/MM/YYYY or DD.MM.YY
                if a <= 31 && b <= 12 && (len_c == 2 || len_c == 4) {
                    if let Some(y) = normalize_year(c as i32) {
                        if let Some(d) = NaiveDate::from_ymd_opt(y, b, a) {
                            let bonus = if len_c == 4 { 25 } else { 15 };
                            results.push((bonus, d));
                            i += 3;
                            continue;
                        }
                    }
                }
            }

            // 2. Day + MonthName + Year: "28 DEC 2026" / "15 MEI 27" / "03 AVR 2027"
            if let (Some(day), Some(month), Some(raw_y)) = (
                digits_of(&toks[i].0),
                parse_month_name(&toks[i + 1].0),
                digits_of(&toks[i + 2].0),
            ) {
                if (1..=31).contains(&day) {
                    if let Some(y) = normalize_year(raw_y as i32) {
                        if let Some(d) = NaiveDate::from_ymd_opt(y, month, day) {
                            results.push((30, d));
                            i += 3;
                            continue;
                        }
                    }
                }
            }
        }

        // 3. Two-token dates: "MM/YYYY", "MM/YY", "DEC 2026", "28 DEC"
        if i + 1 < n && !is_time_pair(i) {
            if let (Some(month), Some(raw_y)) =
                (parse_month_name(&toks[i].0), digits_of(&toks[i + 1].0))
            {
                if let Some(y) = normalize_year(raw_y as i32) {
                    if let Some(d) = last_day_of_month(y, month) {
                        results.push((12, d));
                        i += 2;
                        continue;
                    }
                }
            }

            if let (Some(day), Some(month)) =
                (digits_of(&toks[i].0), parse_month_name(&toks[i + 1].0))
            {
                if (1..=31).contains(&day) {
                    let mut year = today.year();
                    if let Some(mut d) = NaiveDate::from_ymd_opt(year, month, day) {
                        if d < today - chrono::Duration::days(60) {
                            year += 1;
                            if let Some(next_d) = NaiveDate::from_ymd_opt(year, month, day) {
                                d = next_d;
                            }
                        }
                        results.push((8, d));
                        i += 2;
                        continue;
                    }
                }
            }

            if let (Some(m), Some(raw_y)) = (digits_of(&toks[i].0), digits_of(&toks[i + 1].0)) {
                let len_m = toks[i].0.len();
                let len_y = toks[i + 1].0.len();
                if (1..=12).contains(&m) && (len_m == 1 || len_m == 2) && (len_y == 4 || len_y == 2)
                {
                    if let Some(y) = normalize_year(raw_y as i32) {
                        if let Some(d) = last_day_of_month(y, m) {
                            let bonus = if len_y == 4 { 10 } else { 2 };
                            results.push((bonus, d));
                            i += 2;
                            continue;
                        }
                    }
                }
            }
        }

        // 4. Compact single-token glued date: "28122026" or "28DEC26"
        let tok = &toks[i].0;
        let norm = normalize_digit_token(tok);
        if norm.len() == 8 && norm.chars().all(|c| c.is_ascii_digit()) {
            let d1 = norm[0..2].parse::<u32>().unwrap_or(0);
            let m1 = norm[2..4].parse::<u32>().unwrap_or(0);
            let y1 = norm[4..8].parse::<i32>().unwrap_or(0);
            if (1..=31).contains(&d1) && (1..=12).contains(&m1) {
                if let Some(y) = normalize_year(y1) {
                    if let Some(d) = NaiveDate::from_ymd_opt(y, m1, d1) {
                        results.push((12, d));
                    }
                }
            }
        } else if (6..=9).contains(&tok.len()) {
            // Try DDMONYY / DDMONYYYY (e.g., "28DEC26", "05MEI2027")
            if let Some(alpha_start) = tok.find(|c: char| c.is_ascii_alphabetic())
                && let Some(alpha_end) = tok[alpha_start..].find(|c: char| !c.is_ascii_alphabetic())
            {
                let a_end = alpha_start + alpha_end;
                if let (Some(day), Some(month), Some(raw_y)) = (
                    digits_of(&tok[..alpha_start]),
                    parse_month_name(&tok[alpha_start..a_end]),
                    digits_of(&tok[a_end..]),
                ) && let Some(y) = normalize_year(raw_y as i32)
                    && let Some(d) = NaiveDate::from_ymd_opt(y, month, day)
                {
                    results.push((22, d));
                }
            }
        }

        i += 1;
    }

    results
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 24).unwrap()
    }

    #[test]
    fn parses_eu_numeric_and_dot_matrix() {
        assert_eq!(
            parse_expiry_date("THT 28/12/2026", today()),
            NaiveDate::from_ymd_opt(2026, 12, 28)
        );
        assert_eq!(
            parse_expiry_date("EXP: O5.OI.27", today()),
            NaiveDate::from_ymd_opt(2027, 1, 5)
        );
        assert_eq!(
            parse_expiry_date("2027-03-14", today()),
            NaiveDate::from_ymd_opt(2027, 3, 14)
        );
    }

    #[test]
    fn parses_multilingual_belgian_months() {
        assert_eq!(
            parse_expiry_date("Ten minste houdbaar tot: 15 MEI 2027", today()),
            NaiveDate::from_ymd_opt(2027, 5, 15)
        );
        assert_eq!(
            parse_expiry_date("À consommer avant le 03 FÉV 27", today()),
            NaiveDate::from_ymd_opt(2027, 2, 3)
        );
        assert_eq!(
            parse_expiry_date("BBE 10 OKT 2027", today()),
            NaiveDate::from_ymd_opt(2027, 10, 10)
        );
    }

    #[test]
    fn prefers_expiry_over_production_and_ignores_times() {
        let text = "PRD: 01/12/2026 14:22\nDLC: 10/01/2027 08:30";
        assert_eq!(
            parse_expiry_date(text, today()),
            NaiveDate::from_ymd_opt(2027, 1, 10)
        );
    }

    #[test]
    fn parses_month_year_as_end_of_month() {
        assert_eq!(
            parse_expiry_date("BBE 02/2027", today()),
            NaiveDate::from_ymd_opt(2027, 2, 28)
        );
    }
}
