// Port of KiCad 10.0.8 common/pgm_base.cpp.

pub struct LanguageDescription {
    pub canonical_name: &'static str,
    pub label: &'static str,
    pub do_not_translate: bool,
}

const fn language(canonical_name: &'static str, label: &'static str, do_not_translate: bool) -> LanguageDescription {
    LanguageDescription { canonical_name, label, do_not_translate }
}

pub const DEFAULT_LABEL: &str = "Default";

pub const LANGUAGES_LIST: [LanguageDescription; 46] = [
    language("", DEFAULT_LABEL, false),
    language("ar", "العربية", true),
    language("fa_IR", "فارسی", true),
    language("id_ID", "Bahasa Indonesia", true),
    language("bg_BG", "Български", true),
    language("ca_ES", "Català", true),
    language("cs_CZ", "Čeština", true),
    language("da_DK", "Dansk", true),
    language("de", "Deutsch", true),
    language("el_GR", "Ελληνικά", true),
    language("et_EE", "Eesti", true),
    language("en", "English", true),
    language("es", "Español", true),
    language("es_MX", "Español (Latinoamericano)", true),
    language("fr", "Français", true),
    language("he_IL", "עברית", true),
    language("hi_IN", "हिन्दी", true),
    language("hr_HR", "Hrvatski", true),
    language("ko_KR", "한국어", true),
    language("it", "Italiano", true),
    language("lv_LV", "Latviešu", true),
    language("lt_LT", "Lietuvių", true),
    language("hu_HU", "Magyar", true),
    language("nl", "Nederlands", true),
    language("nb_NO", "Norsk Bokmål", true),
    language("ja_JP", "日本語", true),
    language("ka_GE", "ქართული", true),
    language("th_TH", "ภาษาไทย", true),
    language("pl_PL", "Polski", true),
    language("pt_PT", "Português", true),
    language("pt_BR", "Português (Brasil)", true),
    language("ro_RO", "Română", true),
    language("ru_RU", "Русский", true),
    language("sr_RS", "Српски", true),
    language("sk_SK", "Slovenčina", true),
    language("sl_SI", "Slovenščina", true),
    language("fi_FI", "Suomi", true),
    language("sv_SE", "Svenska", true),
    language("vi_VN", "Tiếng Việt", true),
    language("ta_IN", "தமிழ்", true),
    language("te_IN", "తెలుగు", true),
    language("tr_TR", "Türkçe", true),
    language("uk_UA", "Українська", true),
    language("zh_CN", "简体中文", true),
    language("zh_TW", "繁體中文", true),
    language("", "", false),
];

pub fn language_by_label(label: &str) -> Option<&'static LanguageDescription> {
    LANGUAGES_LIST.iter().take_while(|language| !language.label.is_empty()).find(|language| language.label == label)
}

pub fn catalog_folders(canonical_name: &str) -> Vec<&str> {
    let mut folders = vec![canonical_name];
    if let Some((language, _)) = canonical_name.split_once('_') {
        folders.push(language);
    }
    folders
}
