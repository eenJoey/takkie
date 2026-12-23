use std::sync::LazyLock;

use regex::Regex;

pub fn limit(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// Eerste letter groot, de rest blijft staan.
pub fn ucfirst(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// Meerdere items in één keer: gescheiden door komma, puntkomma of regel.
pub fn split_items(input: &str) -> Vec<String> {
    input
        .split([',', ';', '\r', '\n'])
        .map(|item| limit(item.trim(), 255))
        .filter(|item| !item.is_empty())
        .take(50)
        .collect()
}

const NUMBER: &str = r"(?:\d+\s+\d+/\d+|\d+/\d+|\d+[½¼¾⅓⅔⅛]|\d+(?:[.,]\d+)?|[½¼¾⅓⅔⅛])";

static QUANTITY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"^(\s*)({NUMBER})(?:(\s*[-–]\s*)({NUMBER}))?(\s|\p{{L}}|$)")).expect("vaste regex")
});

/// Hoeveelheid vooraan een ingrediënt omrekenen naar een ander aantal personen.
pub fn scale_ingredient(text: &str, factor: f64) -> String {
    if (factor - 1.0).abs() < 0.0001 {
        return text.to_owned();
    }
    let Some(found) = QUANTITY.captures(text) else {
        return text.to_owned();
    };
    let mut result = format!("{}{}", &found[1], format_quantity(quantity(&found[2]) * factor));
    if let (Some(dash), Some(upper)) = (found.get(3), found.get(4)) {
        result.push_str(dash.as_str());
        result.push_str(&format_quantity(quantity(upper.as_str()) * factor));
    }
    result.push_str(&text[found.get(5).map_or(text.len(), |rest| rest.start())..]);

    result
}

fn quantity(number: &str) -> f64 {
    let unicode = |c: char| match c {
        '½' => Some(0.5),
        '¼' => Some(0.25),
        '¾' => Some(0.75),
        '⅓' => Some(1.0 / 3.0),
        '⅔' => Some(2.0 / 3.0),
        '⅛' => Some(0.125),
        _ => None,
    };
    let parse = |part: &str| part.replace(',', ".").parse::<f64>().unwrap_or(0.0);
    let number = number.trim();

    if let Some(fraction) = number.chars().last().and_then(unicode) {
        let whole: String = number.chars().take_while(char::is_ascii_digit).collect();
        return parse(&whole) + fraction;
    }
    number
        .split_whitespace()
        .map(|part| match part.split_once('/') {
            Some((_, bottom)) if parse(bottom) == 0.0 => 0.0,
            Some((top, bottom)) => parse(top) / parse(bottom),
            None => parse(part),
        })
        .sum()
}

fn format_quantity(value: f64) -> String {
    let decimals = match value {
        v if v >= 10.0 => 0,
        v if v >= 1.0 => 1,
        _ => 2,
    };
    let power = 10_f64.powi(decimals);
    // het kleine beetje erbij: 0,125 moet net als in PHP 0,13 worden
    let formatted = format!("{:.*}", decimals as usize, (value * power + 1e-9).round() / power);
    if formatted.contains('.') {
        formatted.trim_end_matches('0').trim_end_matches('.').replace('.', ",")
    } else {
        formatted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_the_leading_quantity() {
        for (text, factor, expected) in [
            ("300 g gehakt", 2.0, "600 g gehakt"),
            ("300 g gehakt", 0.5, "150 g gehakt"),
            ("1,5 el olijfolie", 2.0, "3 el olijfolie"),
            ("1/2 ui", 2.0, "1 ui"),
            ("1 1/2 dl melk", 2.0, "3 dl melk"),
            ("½ tl zout", 0.5, "0,25 tl zout"),
            ("1½ kg aardappels", 2.0, "3 kg aardappels"),
            ("2-3 tenen knoflook", 2.0, "4-6 tenen knoflook"),
            ("400g tomatenblokjes", 1.5, "600g tomatenblokjes"),
            ("1 ei", 4.0 / 3.0, "1,3 ei"),
            ("naar smaak crème fraîche", 2.0, "naar smaak crème fraîche"),
            ("wraps (8 stuks)", 2.0, "wraps (8 stuks)"),
            ("1/2 ui", 1.0, "1/2 ui"),
        ] {
            assert_eq!(scale_ingredient(text, factor), expected, "{text} × {factor}");
        }
    }

    #[test]
    fn splits_quick_add_input() {
        assert_eq!(split_items(" melk, brood;\r\n ,kaas "), ["melk", "brood", "kaas"]);
        assert_eq!(split_items(&"x,".repeat(80)).len(), 50);
    }
}
