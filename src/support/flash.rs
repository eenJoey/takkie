use laravel::http::Redirect;
use serde::{Deserialize, Serialize};

use super::Refused;
use super::hero::XpGain;

/// Melding die na de redirect één keer verschijnt; `resources/js/app.js` zet dit om in events.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Flash {
    pub toast: Option<Toast>,
    pub celebration: Option<Celebration>,
    pub confetti: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Toast {
    #[serde(rename = "type")]
    pub kind: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Celebration {
    pub emoji: String,
    pub heading: String,
    pub text: String,
    pub big: bool,
}

impl Flash {
    pub fn success(message: impl Into<String>) -> Self {
        Self::toast("success", message)
    }

    pub fn error(message: impl Into<String>) -> Self {
        Self::toast("error", message)
    }

    fn toast(kind: &str, message: impl Into<String>) -> Self {
        Self {
            toast: Some(Toast {
                kind: kind.to_owned(),
                message: message.into(),
            }),
            ..Self::default()
        }
    }

    pub fn celebrate(mut self, celebration: Option<Celebration>) -> Self {
        self.celebration = celebration;
        self
    }

    pub fn celebrate_level(self, gain: Option<&XpGain>) -> Self {
        self.celebrate(gain.filter(|gain| gain.leveled_up()).map(XpGain::celebration))
    }

    pub fn confetti(mut self) -> Self {
        self.confetti = true;
        self
    }

    pub fn back(self) -> Redirect {
        self.on(Redirect::back())
    }

    pub fn to(self, path: impl AsRef<str>) -> Redirect {
        self.on(Redirect::to(path.as_ref()))
    }

    pub fn on(self, redirect: Redirect) -> Redirect {
        redirect.with("flash", self)
    }
}

/// Weigering van een actie als melding tonen; andere fouten gaan gewoon door.
pub fn refusal(error: laravel::Error) -> laravel::Result<Redirect> {
    match error.downcast_ref::<Refused>() {
        Some(Refused(message)) => Ok(Flash::error(message.as_str()).back()),
        None => Err(error),
    }
}
