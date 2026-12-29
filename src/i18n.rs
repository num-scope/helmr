use cpui::{Locale, Ui, i18n::Translations};
use serde::{Deserialize, Serialize};
use std::sync::{LazyLock, OnceLock, RwLock};

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Language {
    #[serde(rename = "zh-CN")]
    Chinese,
    #[serde(rename = "en-US")]
    English,
    #[default]
    #[serde(rename = "system", other)]
    System,
}

fn translations() -> Translations {
    Translations::new()
        .add("en-US", include_str!("../locales/en-US.ftl"))
        .add("zh-CN", include_str!("../locales/zh-CN.ftl"))
}

// CPUI negotiates the system language when installing the catalog. Keep that
// choice so switching back to System works after an explicit selection.
static SYSTEM: LazyLock<String> = LazyLock::new(|| {
    translations().install();
    cpui::i18n::language().expect("installed translations")
});

impl Language {
    fn tag(self) -> &'static str {
        let system = LazyLock::force(&SYSTEM);
        match self {
            Self::System => system,
            Self::Chinese => "zh-CN",
            Self::English => "en-US",
        }
    }

    pub fn install(self) {
        let mut current = CURRENT.write().unwrap();
        cpui::i18n::set_language(self.tag());
        *current = self;
    }

    pub fn locale(self) -> Locale {
        Locale::for_language(self.tag()).unwrap_or_default()
    }

    pub fn apply(self, ui: &mut Ui) {
        let mut current = CURRENT.write().unwrap();
        ui.set_language(self.tag());
        *current = self;
    }
}

// Borrowed labels are also used outside UI frames, e.g. for notifications.
// Cache only fixed labels, never user data or interpolated messages.
static CURRENT: RwLock<Language> = RwLock::new(Language::System);

pub fn text(id: &'static str, cache: &'static [OnceLock<String>; 2]) -> &'static str {
    let current = CURRENT.read().unwrap();
    cache[usize::from(current.tag() == "zh-CN")].get_or_init(|| cpui::t!(id).to_string())
}

macro_rules! tr {
    ($id:expr) => {{
        const ID: &str = $id;
        static CACHE: [std::sync::OnceLock<String>; 2] = [const { std::sync::OnceLock::new() }; 2];
        $crate::i18n::text(ID, &CACHE)
    }};
    ($id:literal, $($arg:ident = $value:expr),+ $(,)?) => {
        cpui::t!($id, $($arg = $value),+).to_string()
    };
}

#[test]
fn catalogs_have_matching_messages_and_arguments() {
    let problems = translations().check();
    assert!(problems.is_empty(), "{problems:#?}");
}
