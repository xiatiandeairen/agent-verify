//! The language of what the user reads: the line that says where a run is, and both reports. The
//! agent knows which one the user speaks and picks it at `av start`; the run keeps it. What `av`
//! says to the agent, and what the agent recorded, is not translated.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    /// Also what a run recorded before there was a choice is in.
    #[default]
    Zh,
    En,
}

impl Lang {
    /// What `av start --lang` takes.
    pub const NAMES: [&'static str; 2] = ["zh", "en"];

    pub fn parse(name: &str) -> Option<Lang> {
        match name {
            "zh" => Some(Lang::Zh),
            "en" => Some(Lang::En),
            _ => None,
        }
    }

    pub fn is_default(&self) -> bool {
        *self == Lang::default()
    }

    pub fn pick<'a>(self, zh: &'a str, en: &'a str) -> &'a str {
        match self {
            Lang::Zh => zh,
            Lang::En => en,
        }
    }

    /// Items one after another: `a、b` or `a, b`.
    pub fn list<S: AsRef<str>>(self, items: &[S]) -> String {
        let items: Vec<&str> = items.iter().map(AsRef::as_ref).collect();
        items.join(self.pick("、", ", "))
    }
}

/// `format!` with the wording of the language: `say!(lang, "共 {} 行", "{} lines", n)`.
macro_rules! say {
    ($lang:expr, $zh:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        match $lang {
            $crate::lang::Lang::Zh => format!($zh $(, $arg)*),
            $crate::lang::Lang::En => format!($en $(, $arg)*),
        }
    };
}
pub(crate) use say;
