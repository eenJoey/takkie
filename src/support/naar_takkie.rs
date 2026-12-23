use crate::http::handlers::recipes;
use laravel::prelude::*;

const SOURCE: &str = include_str!("../../resources/naar-takkie/script.js");

pub fn bookmarklet() -> laravel::Result<String> {
    // zelfde tekens als rawurlencode
    let encoded: String = script("location.href=u;")?
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => char::from(byte).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect();

    Ok(format!("javascript:{encoded}"))
}

pub fn shortcut_script() -> laravel::Result<String> {
    script("completion(u);")
}

fn script(done: &str) -> laravel::Result<String> {
    let url = serde_json::to_string(&route!(recipes::create)?)?;

    Ok(SOURCE.trim().replace("__TAKKIE__", &url).replace("__DONE__", done))
}
