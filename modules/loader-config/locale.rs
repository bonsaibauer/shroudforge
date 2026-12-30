use std::sync::OnceLock;

const PROJECT_SETTINGS: &str = include_str!("../ui-resources/project.inlang/settings.json");

struct LocaleSettings {
    base_locale: String,
    locales: Vec<String>,
}

fn settings() -> &'static LocaleSettings {
    static SETTINGS: OnceLock<LocaleSettings> = OnceLock::new();
    SETTINGS.get_or_init(|| {
        let value: serde_json::Value =
            serde_json::from_str(PROJECT_SETTINGS).expect("locale project settings must be valid");
        LocaleSettings {
            base_locale: value["baseLocale"]
                .as_str()
                .expect("locale project settings must define a base locale")
                .to_owned(),
            locales: value["locales"]
                .as_array()
                .expect("locale project settings must define locales")
                .iter()
                .map(|locale| {
                    locale
                        .as_str()
                        .expect("locale identifiers must be strings")
                        .to_owned()
                })
                .collect(),
        }
    })
}

/// Returns the locale IDs maintained by the shared Inlang translation project.
pub fn supported_locales() -> &'static [String] {
    &settings().locales
}

/// Checks a saved locale selection against the shared translation project.
pub fn is_valid_locale_setting(locale: &str) -> bool {
    locale == "system" || locale == "en" || supported_locales().iter().any(|item| item == locale)
}

/// Normalizes an invalid or missing saved selection to the automatic system mode.
pub fn normalized_locale_setting(locale: Option<&str>) -> String {
    locale
        .filter(|locale| is_valid_locale_setting(locale))
        .unwrap_or("system")
        .to_owned()
}

/// Resolves an explicit selection or the operating system's preferred locale to a catalog ID.
pub fn resolve_ui_locale(locale: Option<&str>) -> String {
    let selection = normalized_locale_setting(locale);
    if selection != "system" {
        return if selection == "en" {
            "en-GB".to_owned()
        } else {
            selection
        };
    }

    for candidate in sys_locale::get_locales() {
        let candidate = candidate
            .split(|character| character == '.' || character == '@')
            .next()
            .unwrap_or_default()
            .replace('_', "-")
            .to_ascii_lowercase();
        if let Some(locale) = supported_locales()
            .iter()
            .find(|locale| locale.to_ascii_lowercase() == candidate)
        {
            return locale.clone();
        }

        let language = candidate.split('-').next().unwrap_or_default();
        if let Some(locale) = supported_locales()
            .iter()
            .find(|locale| locale.eq_ignore_ascii_case(language))
        {
            return locale.clone();
        }
    }

    settings().base_locale.clone()
}
