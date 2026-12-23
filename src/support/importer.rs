use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::LazyLock;

use laravel::http::client::{self, Client, reqwest};
use laravel::prelude::*;
use laravel::stream::TryStreamExt;
use regex::Regex;
use reqwest::Url;
use scraper::{Html, Selector};
use serde::Serialize;
use serde_json::{Map, Value};

use super::{refused, text::limit};

const MAX_REDIRECTS: usize = 3;
const MAX_BYTES: usize = 3_000_000;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ImportedRecipe {
    pub title: String,
    pub servings: Option<u8>,
    pub instructions: String,
    pub ingredients: Vec<String>,
    pub tags: Vec<String>,
}

pub async fn import(url: &str) -> laravel::Result<ImportedRecipe> {
    let html = fetch(url.trim()).await?;

    match find_recipe(&html) {
        Some(recipe) => Ok(from_schema(&recipe)),
        None => Err(refused("Geen recept gevonden op deze pagina")),
    }
}

pub fn from_schema(recipe: &Map<String, Value>) -> ImportedRecipe {
    let get = |key: &str| recipe.get(key).filter(|value| !value.is_null()).unwrap_or(&Value::Null);
    let ingredients = match get("recipeIngredient") {
        Value::Null => get("ingredients"),
        found => found,
    };
    let mut tags: Vec<String> = Vec::new();
    for value in [get("keywords"), get("recipeCategory"), get("recipeCuisine")] {
        let names = match value {
            Value::String(names) => names.split(',').map(str::to_owned).collect(),
            other => strings(other),
        };
        for tag in names
            .iter()
            .map(|tag| limit(&clean_text(tag), 50))
            .filter(|tag| !tag.is_empty())
        {
            if tags.len() < 20 && !tags.iter().any(|known| known.to_lowercase() == tag.to_lowercase()) {
                tags.push(tag);
            }
        }
    }

    ImportedRecipe {
        title: limit(&clean(get("name")), 255),
        servings: servings(get("recipeYield")),
        instructions: instructions(get("recipeInstructions")),
        ingredients: strings(ingredients)
            .iter()
            .map(|item| limit(&clean_text(item), 255))
            .filter(|item| !item.is_empty())
            .take(200)
            .collect(),
        tags,
    }
}

async fn fetch(url: &str) -> laravel::Result<String> {
    let unreachable = || refused("De pagina kon niet worden opgehaald");
    let mut url = parse_url(url)?;

    for _ in 0..=MAX_REDIRECTS {
        // elke sprong opnieuw controleren, en verbinden met precies het gecontroleerde adres
        let address = safe_address(&url).await?;
        let host = url.host_str().unwrap_or_default().to_owned();
        let http = Client::new()
            .timeout(8.seconds())
            .configure_transport(move |transport| {
                transport
                    .redirect(reqwest::redirect::Policy::none())
                    .no_proxy()
                    .resolve(&host, address)
            });
        let request = http
            .get(url.as_str())
            .header("user-agent", "Takkie recept-import")
            .header("accept", "text/html");
        let response = match request.stream().await {
            Ok(response) => response,
            Err(client::Error::Connection(_)) => return Err(unreachable()),
            Err(error) => return Err(error.into()),
        };
        let status = response.status().as_u16();

        if (300..400).contains(&status)
            && let Some(location) = response.header("location")
        {
            url = check_url(url.join(location).map_err(|_| invalid_link())?)?;
            continue;
        }
        if matches!(status, 401 | 403 | 429) {
            return Err(refused(
                "Deze website blokkeert het ophalen door apps. Neem het recept over met kopiëren en plakken.",
            ));
        }
        if !(200..300).contains(&status) {
            return Err(unreachable());
        }

        let mut body = Vec::new();
        let mut chunks = response.chunks();
        while let Some(chunk) = chunks.try_next().await.map_err(|_| unreachable())? {
            body.extend_from_slice(&chunk);
            if body.len() > MAX_BYTES {
                return Err(refused("Deze pagina is te groot"));
            }
        }

        return Ok(String::from_utf8_lossy(&body).into_owned());
    }

    Err(refused("Te veel doorverwijzingen"))
}

fn invalid_link() -> laravel::Error {
    refused("Vul een geldige link in (https://…)")
}

fn parse_url(url: &str) -> laravel::Result<Url> {
    check_url(Url::parse(url).map_err(|_| invalid_link())?)
}

fn check_url(url: Url) -> laravel::Result<Url> {
    let valid = matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some_and(|host| !host.is_empty())
        && url.username().is_empty()
        && url.password().is_none()
        && matches!(url.port_or_known_default(), Some(80 | 443));

    if valid { Ok(url) } else { Err(invalid_link()) }
}

async fn safe_address(url: &Url) -> laravel::Result<SocketAddr> {
    let host = url.host_str().unwrap_or_default().trim_matches(['[', ']']).to_owned();
    let port = url.port_or_known_default().unwrap_or(443);
    let addresses: Vec<IpAddr> = match host.parse::<IpAddr>() {
        Ok(address) => vec![address],
        Err(_) => resolve(&host).await,
    };
    // shortcut: alleen IPv4, net als de PHP-app; IPv6 toevoegen als de server dat krijgt
    let v4: Vec<IpAddr> = addresses.iter().copied().filter(IpAddr::is_ipv4).collect();
    if v4.is_empty() {
        return Err(refused(if addresses.is_empty() {
            "Deze website bestaat niet"
        } else {
            "Dit adres is niet toegestaan"
        }));
    }
    if !v4.iter().all(|ip| matches!(ip, IpAddr::V4(ip) if is_public(*ip))) {
        return Err(refused("Dit adres is niet toegestaan"));
    }

    Ok(SocketAddr::new(v4[0], port))
}

#[cfg(not(test))]
async fn resolve(host: &str) -> Vec<IpAddr> {
    tokio::net::lookup_host((host, 443))
        .await
        .map(|found| found.map(|a| a.ip()).collect())
        .unwrap_or_default()
}

/// DNS in tests: alles is publiek, `intern.test` en `localhost` wijzen naar binnen.
#[cfg(test)]
async fn resolve(host: &str) -> Vec<IpAddr> {
    vec![match host {
        "intern.test" => IpAddr::from([10, 0, 0, 5]),
        "localhost" => IpAddr::from([127, 0, 0, 1]),
        _ => IpAddr::from([93, 184, 216, 34]),
    }]
}

fn is_public(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();

    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_multicast()
        || ip.is_documentation()
        || a == 0
        || a >= 240
        || (a == 100 && (64..128).contains(&b))
        || (a == 192 && b == 0 && c == 0)
        || (a == 198 && (18..20).contains(&b)))
}

fn find_recipe(html: &str) -> Option<Map<String, Value>> {
    static SCRIPTS: LazyLock<Selector> =
        LazyLock::new(|| Selector::parse(r#"script[type="application/ld+json"]"#).expect("vaste selector"));

    Html::parse_document(html)
        .select(&SCRIPTS)
        .find_map(|script| search_json(&script.text().collect::<String>()))
        .or_else(|| find_in_next_flight(html))
}

/// Next.js-sites (zoals Picnic) zetten het recept in de datastroom in plaats van in een ld+json-tag.
fn find_in_next_flight(html: &str) -> Option<Map<String, Value>> {
    static CHUNK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?s)self\.__next_f\.push\(\[1,("(?:[^"\\]|\\.)*")\]\)"#).expect("vaste regex"));
    static BLOCK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?:^|\n)[0-9a-f]+:T([0-9a-f]+),").expect("vaste regex"));

    let flight: String = CHUNK
        .captures_iter(html)
        .filter_map(|found| serde_json::from_str::<String>(&found[1]).ok())
        .collect();

    BLOCK.captures_iter(&flight).find_map(|found| {
        let start = found.get(0)?.end();
        // de lengte telt bytes
        let length = usize::from_str_radix(&found[1], 16).ok()?;
        search_json(flight.get(start..start.checked_add(length)?.min(flight.len()))?)
    })
}

fn search_json(json: &str) -> Option<Map<String, Value>> {
    search_recipe(&serde_json::from_str(json.trim()).ok()?)
}

fn has_type(node: &Map<String, Value>, wanted: &str) -> bool {
    match node.get("@type") {
        Some(Value::String(kind)) => kind == wanted,
        Some(Value::Array(kinds)) => kinds.iter().any(|kind| kind == wanted),
        _ => false,
    }
}

fn search_recipe(node: &Value) -> Option<Map<String, Value>> {
    match node {
        Value::Object(node) if has_type(node, "Recipe") => Some(node.clone()),
        Value::Object(node) => node.get("@graph")?.as_array()?.iter().find_map(search_recipe),
        Value::Array(nodes) => nodes.iter().find_map(search_recipe),
        _ => None,
    }
}

fn instructions(value: &Value) -> String {
    fn walk(node: &Value, lines: &mut Vec<String>) {
        match node {
            Value::String(text) => lines.push(clean_text(text)),
            Value::Array(nodes) => nodes.iter().for_each(|node| walk(node, lines)),
            Value::Object(node) if has_type(node, "HowToSection") => {
                lines.push(node.get("name").map(clean).unwrap_or_default());
                if let Some(steps) = node.get("itemListElement") {
                    walk(steps, lines);
                }
            }
            Value::Object(node) => {
                let text = node
                    .get("text")
                    .filter(|text| !text.is_null())
                    .or_else(|| node.get("name"));
                lines.push(text.map(clean).unwrap_or_default());
            }
            _ => {}
        }
    }
    let mut lines = Vec::new();
    walk(value, &mut lines);
    lines.retain(|line| !line.is_empty());

    limit(&lines.join("\n"), 19_000)
}

fn servings(value: &Value) -> Option<u8> {
    static DIGITS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[0-9]+").expect("vaste regex"));
    let items = match value {
        Value::Array(items) => items.iter().collect(),
        single => vec![single],
    };

    items.into_iter().find_map(|item| {
        let text = clean(item);
        DIGITS
            .find(&text)?
            .as_str()
            .parse()
            .ok()
            .filter(|servings| (1..=50).contains(servings))
    })
}

fn strings(value: &Value) -> Vec<String> {
    match value {
        Value::String(text) => vec![text.clone()],
        Value::Array(items) => items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

/// Gegevens uit de browser (Naar Takkie) kunnen van alles bevatten.
fn clean(value: &Value) -> String {
    match value {
        Value::String(text) => clean_text(text),
        Value::Number(number) => number.to_string(),
        _ => String::new(),
    }
}

fn clean_text(text: &str) -> String {
    // eerst tags weg, dan entiteiten: `&lt;b&gt;` blijft zo leesbare tekst
    let plain: String = Html::parse_fragment(text).root_element().text().collect();

    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use laravel::http::client;
    use serde_json::json;

    use super::*;

    fn page(json_ld: Value) -> String {
        format!(r#"<html><head><script type="application/ld+json">{json_ld}</script></head><body>Hoi</body></html>"#)
    }

    #[laravel::test]
    async fn reads_a_schema_org_recipe(_app: laravel::Application) {
        let html = page(json!({"@context": "https://schema.org", "@graph": [
            {"@type": "WebPage", "name": "Pagina"},
            {
                "@type": ["Recipe"],
                "name": "Pasta &amp; pesto",
                "recipeIngredient": ["200 g pasta", "1 ui, gesnipperd", ""],
                "recipeInstructions": [
                    {"@type": "HowToStep", "text": "Kook de <b>pasta</b>."},
                    {"@type": "HowToSection", "name": "Saus", "itemListElement": [{"@type": "HowToStep", "text": "Meng de pesto."}]},
                ],
                "recipeYield": ["4", "4 personen"],
                "keywords": "pasta, snel",
                "recipeCuisine": ["Italiaans"],
            },
        ]}));
        let _http = client::fake().with("https://voorbeeld.test/*", html);

        assert_eq!(
            import("https://voorbeeld.test/recept/pasta").await.unwrap(),
            ImportedRecipe {
                title: "Pasta & pesto".into(),
                servings: Some(4),
                instructions: "Kook de pasta.\nSaus\nMeng de pesto.".into(),
                ingredients: vec!["200 g pasta".into(), "1 ui, gesnipperd".into()],
                tags: vec!["pasta".into(), "snel".into(), "Italiaans".into()],
            }
        );
    }

    #[laravel::test]
    async fn follows_safe_redirects(_app: laravel::Application) {
        let _http = client::fake()
            .with(
                "https://voorbeeld.test/kort",
                client::response().status(301).header("Location", "/recept"),
            )
            .with(
                "https://voorbeeld.test/recept",
                page(json!({"@type": "Recipe", "name": "Soep", "recipeInstructions": "Koken"})),
            );

        assert_eq!(import("https://voorbeeld.test/kort").await.unwrap().title, "Soep");
    }

    #[laravel::test]
    async fn blocks_internal_addresses_also_after_a_redirect(_app: laravel::Application) {
        let http = client::fake()
            .with(
                "https://voorbeeld.test/stiekem",
                client::response()
                    .status(302)
                    .header("Location", "http://intern.test/admin"),
            )
            .with("*", page(json!({"@type": "Recipe", "name": "Mag niet"})));

        for url in [
            "http://localhost/",
            "http://127.0.0.1/",
            "http://2130706433/",
            "http://[::1]/",
            "http://[::ffff:10.0.0.1]/",
            "http://100.64.0.1/",
            "http://intern.test/",
            "http://169.254.169.254/latest",
            "https://voorbeeld.test/stiekem",
        ] {
            assert_eq!(
                import(url).await.unwrap_err().to_string(),
                "Dit adres is niet toegestaan",
                "{url}"
            );
        }
        for url in [
            "ftp://voorbeeld.test/",
            "file:///etc/passwd",
            "https://user:pw@voorbeeld.test/",
            "https://voorbeeld.test:8080/",
        ] {
            assert_eq!(
                import(url).await.unwrap_err().to_string(),
                "Vul een geldige link in (https://…)",
                "{url}"
            );
        }

        http.assert_sent_count(1);
    }

    #[laravel::test]
    async fn reads_a_recipe_from_next_js_flight_data(_app: laravel::Application) {
        let json = json!({"@type": "Recipe", "name": "Burrito's met gehakt", "recipeIngredient": ["300 g gehakt", "8 wraps"], "recipeInstructions": [{"@type": "HowToStep", "text": "Bak het gehakt."}]}).to_string();
        let flight = format!(
            "0:{}\n25:T{:x},{json}\n26:[]",
            r#"["$","div",null,{"className":"x"}]"#.repeat(20_000),
            json.len()
        );
        let html = format!(
            "<html><body><script>self.__next_f.push([1,{}])</script></body></html>",
            Value::from(flight)
        );
        let _http = client::fake().with("*", html);

        let recipe = import("https://voorbeeld.test/nl/recepten/burritos").await.unwrap();
        assert_eq!(recipe.title, "Burrito's met gehakt");
        assert_eq!(recipe.ingredients, ["300 g gehakt", "8 wraps"]);
        assert_eq!(recipe.instructions, "Bak het gehakt.");
    }

    #[laravel::test]
    async fn blocked_and_empty_pages_get_a_clear_message(_app: laravel::Application) {
        let _http = client::fake()
            .with("*/blog", "<html><body>Geen recept</body></html>")
            .with("*", client::response().status(403));

        assert_eq!(
            import("https://voorbeeld.test/blog").await.unwrap_err().to_string(),
            "Geen recept gevonden op deze pagina"
        );
        assert_eq!(
            import("https://voorbeeld.test/allerhande")
                .await
                .unwrap_err()
                .to_string(),
            "Deze website blokkeert het ophalen door apps. Neem het recept over met kopiëren en plakken."
        );
    }

    #[test]
    fn junk_from_the_browser_is_ignored() {
        let recipe = json!({"name": ["raar"], "recipeIngredient": [{"x": 1}, "ui"]});
        let imported = from_schema(recipe.as_object().unwrap());

        assert_eq!(imported.title, "");
        assert_eq!(imported.ingredients, ["ui"]);
    }
}
