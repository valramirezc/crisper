/// Normalizes product and recipe ingredient names for fast, accurate fuzzy matching
/// (e.g., "Organic Baby Spinach" -> "spinach", "Cherry Tomatoes" -> "tomato").
pub fn canonicalize_ingredient(raw: &str) -> String {
    let cleaned: String = raw
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == ' ' { c } else { ' ' })
        .collect();

    let stop_words = [
        "organic", "fresh", "raw", "baby", "ripe", "large", "small", "medium",
        "whole", "sliced", "diced", "chopped", "minced", "grated", "shredded",
        "boneless", "skinless", "unsalted", "salted", "extra", "virgin", "low",
        "fat", "free", "range", "greek", "plain", "natural", "cherry", "heirloom",
        "roma", "sweet", "red", "yellow", "green", "white", "black", "pack",
        "bunch", "bag", "can", "canned", "jar", "bottle", "of", "the", "and",
    ];

    let mut tokens: Vec<&str> = cleaned
        .split_whitespace()
        .filter(|w| !w.is_empty() && !stop_words.contains(w))
        .collect();

    if tokens.is_empty() {
        tokens = cleaned.split_whitespace().collect();
    }

    let joined = tokens.join(" ");

    // Common culinary aliases
    match joined.as_str() {
        "tomatoes" | "tomato" => "tomato".to_string(),
        "potatoes" | "potato" => "potato".to_string(),
        "eggs" | "egg" => "egg".to_string(),
        "carrots" | "carrot" => "carrot".to_string(),
        "onions" | "onion" | "shallot" | "shallots" => "onion".to_string(),
        "mushrooms" | "mushroom" | "cremini" | "cremini mushroom" | "cremini mushrooms"
        | "shiitake" | "shiitake mushroom" | "shiitake mushrooms"
        | "button mushroom" | "button mushrooms" | "portobello mushroom" | "portobello mushrooms" => {
            "mushroom".to_string()
        }
        "peppers" | "bell pepper" | "bell peppers" | "capsicum" => "bell pepper".to_string(),
        "zucchinis" | "zucchini" | "courgette" | "courgettes" => "zucchini".to_string(),
        "eggplants" | "eggplant" | "aubergine" => "eggplant".to_string(),
        "avocados" | "avocado" => "avocado".to_string(),
        "lemons" | "lemon" | "lemon juice" => "lemon".to_string(),
        "limes" | "lime" | "lime juice" => "lime".to_string(),
        "garlic cloves" | "garlic clove" | "garlic" => "garlic".to_string(),
        "chicken breast" | "chicken thighs" | "chicken thigh" | "chicken" => {
            "chicken".to_string()
        }
        "salmon fillet" | "salmon" => "salmon".to_string(),
        "milk" | "dairy milk" | "skim milk" | "oat milk" => "milk".to_string(),
        "yogurt" | "yoghurt" => "yogurt".to_string(),
        "parmesan" | "parmigiano" | "parmesan cheese" => "parmesan".to_string(),
        "mozzarella" | "mozzarella cheese" => "mozzarella".to_string(),
        "cheddar" | "cheddar cheese" => "cheddar".to_string(),
        "feta" | "feta cheese" => "feta".to_string(),
        "cucumbers" | "cucumber" => "cucumber".to_string(),
        "bananas" | "banana" => "banana".to_string(),
        "strawberries" | "strawberry" => "strawberry".to_string(),
        "blueberries" | "blueberry" => "blueberry".to_string(),
        "spaghetti" | "penne" | "fusilli" | "tagliatelle" | "pasta" => "pasta".to_string(),
        "rice" | "jasmine rice" | "basmati rice" | "brown rice" => "rice".to_string(),
        "bread" | "sourdough" | "sourdough bread" | "baguette" | "toast" => "bread".to_string(),
        "olive oil" | "evoo" => "olive oil".to_string(),
        "soy sauce" | "tamari" => "soy sauce".to_string(),
        "cilantro" | "coriander" => "cilantro".to_string(),
        "scallion" | "scallions" | "spring onion" | "spring onions" => "scallion".to_string(),
        "broccolini" | "broccoli" | "broccoli florets" => "broccoli".to_string(),
        "kale" | "lacinato kale" => "kale".to_string(),
        "spinach" | "spinach leaves" => "spinach".to_string(),
        "tofu" | "firm tofu" | "silken tofu" => "tofu".to_string(),
        "chickpeas" | "chickpea" | "garbanzo" => "chickpeas".to_string(),
        "tortillas" | "tortilla" | "wraps" | "wrap" => "tortilla".to_string(),
        "herbs" | "parsley" | "flat leaf parsley" => "parsley".to_string(),
        "basil" | "basil leaves" => "basil".to_string(),
        other => singularize(other),
    }
}

fn singularize(s: &str) -> String {
    if s.len() <= 3 {
        return s.to_string();
    }
    if let Some(stem) = s.strip_suffix("ies") {
        if stem.len() >= 2 {
            return format!("{stem}y");
        }
    }
    if let Some(stem) = s.strip_suffix("es") {
        if stem.ends_with("ch") || stem.ends_with("sh") || stem.ends_with('x') {
            return stem.to_string();
        }
    }
    if let Some(stem) = s.strip_suffix('s') {
        if !stem.ends_with('s') && !stem.ends_with('u') {
            return stem.to_string();
        }
    }
    s.to_string()
}

/// Checks whether a fridge item canonical name satisfies a recipe ingredient canonical name.
pub fn ingredients_match(fridge_canonical: &str, recipe_canonical: &str) -> bool {
    if fridge_canonical == recipe_canonical {
        return true;
    }
    if fridge_canonical.is_empty() || recipe_canonical.is_empty() {
        return false;
    }
    // Generic "cheese" matches specific cheeses only one way (mozzarella satisfies "cheese").
    if recipe_canonical == "cheese"
        && matches!(
            fridge_canonical,
            "cheddar" | "mozzarella" | "parmesan" | "feta" | "ricotta" | "gouda" | "brie" | "cheese"
        )
    {
        return true;
    }
    if recipe_canonical == "greens"
        && matches!(
            fridge_canonical,
            "spinach" | "kale" | "arugula" | "lettuce" | "chard" | "greens"
        )
    {
        return true;
    }
    if recipe_canonical == "berry" || recipe_canonical == "berries" {
        if matches!(
            fridge_canonical,
            "strawberry" | "blueberry" | "raspberry" | "blackberry"
        ) {
            return true;
        }
    }
    // Token containment for compound names like "greek yogurt" vs "yogurt"
    let f_tokens: Vec<&str> = fridge_canonical.split_whitespace().collect();
    let r_tokens: Vec<&str> = recipe_canonical.split_whitespace().collect();
    if f_tokens.len() == 1 && r_tokens.len() > 1 {
        return r_tokens.contains(&f_tokens[0]);
    }
    if r_tokens.len() == 1 && f_tokens.len() > 1 {
        return f_tokens.contains(&r_tokens[0]);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonicalizes_common_products() {
        assert_eq!(canonicalize_ingredient("Organic Baby Spinach"), "spinach");
        assert_eq!(canonicalize_ingredient("Cherry Tomatoes"), "tomato");
        assert_eq!(canonicalize_ingredient("Free Range Large Eggs"), "egg");
        assert_eq!(canonicalize_ingredient("Cremini Mushrooms"), "mushroom");
        assert_eq!(canonicalize_ingredient("Greek Yogurt"), "yogurt");
    }

    #[test]
    fn matches_aliases_and_generics() {
        assert!(ingredients_match("mozzarella", "cheese"));
        assert!(ingredients_match("spinach", "greens"));
        assert!(ingredients_match("strawberry", "berries"));
        assert!(ingredients_match("tomato", "tomato"));
        assert!(!ingredients_match("tomato", "potato"));
    }
}
