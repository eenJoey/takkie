pub mod flash;
pub mod hero;
pub mod importer;
pub mod naar_takkie;
pub mod push;
pub mod smtp;
pub mod text;
pub mod today;

/// Een regel van de app houdt de actie tegen; de tekst is bedoeld voor de gebruiker.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct Refused(pub String);

pub fn refused(message: impl Into<String>) -> laravel::Error {
    Refused(message.into()).into()
}
