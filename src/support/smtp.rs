use laravel::config::Section;
use laravel::mail::{Email, SentMessage, Transport};
use lettre::message::{Mailbox, MultiPart, SinglePart};
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

#[derive(Clone, Section)]
pub struct SmtpConfig {
    #[env("MAIL_URL")]
    pub url: Option<String>,
}

/// Laravel Rust heeft (nog) geen SMTP; `MAIL_URL` is bijvoorbeeld `smtps://gebruiker:wachtwoord@host:465`.
pub struct Smtp(AsyncSmtpTransport<Tokio1Executor>);

impl Smtp {
    pub fn from_url(url: &str) -> laravel::Result<Self> {
        Ok(Self(AsyncSmtpTransport::<Tokio1Executor>::from_url(url)?.build()))
    }
}

fn mailbox(address: &laravel::mail::Address) -> laravel::Result<Mailbox> {
    Ok(Mailbox::new(
        address.name().map(str::to_owned),
        address.email().parse()?,
    ))
}

impl Transport for Smtp {
    async fn send(&self, email: &Email) -> laravel::Result<SentMessage> {
        // shortcut: geen cc, bcc of bijlagen; toevoegen zodra een mail die gebruikt
        let mut message = Message::builder().from(mailbox(email.from())?).subject(email.subject());
        for to in email.to() {
            message = message.to(mailbox(to)?);
        }
        let html = email.html().unwrap_or_default().to_owned();
        let message = match email.text() {
            Some(text) => message.multipart(MultiPart::alternative_plain_html(text.to_owned(), html))?,
            None => message.singlepart(SinglePart::html(html))?,
        };
        let response = self.0.send(message).await?;

        Ok(SentMessage::new(response.message().collect::<Vec<_>>().join(" ")))
    }
}
