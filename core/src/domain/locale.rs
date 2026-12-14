//! Idioma do app: o que o usuário lê (telas, erros, mensagens geradas) e o que os modelos recebem (prompts, descrições
//! das ferramentas). Português do Brasil e inglês.
//!
//! O idioma em uso é do processo inteiro: o núcleo serve uma pessoa só, e a troca vale para tudo o que for gerado dali em
//! diante. O que já foi gravado (mensagens, comentários) fica no idioma em que nasceu.
use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

/// Idioma efetivo. As chaves serializadas são contrato (preferências gravadas e JSON-RPC): não renomear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Locale {
    #[default]
    #[serde(rename = "pt-BR")]
    PtBr,
    #[serde(rename = "en")]
    En,
}

impl Locale {
    /// Idioma do sistema (tag BCP 47, ex.: `pt-BR`, `en-US`): qualquer português abre em português; o resto, em inglês.
    pub fn from_system_tag(tag: &str) -> Self {
        if tag.trim().to_ascii_lowercase().starts_with("pt") { Locale::PtBr } else { Locale::En }
    }

    fn to_index(self) -> u8 {
        match self {
            Locale::PtBr => 0,
            Locale::En => 1,
        }
    }

    fn from_index(index: u8) -> Self {
        if index == 1 { Locale::En } else { Locale::PtBr }
    }
}

/// Escolha do usuário: seguir o sistema ou um idioma fixo. Chaves persistidas: não renomear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LanguagePreference {
    #[default]
    #[serde(rename = "system")]
    System,
    #[serde(rename = "pt-BR")]
    PtBr,
    #[serde(rename = "en")]
    En,
}

impl LanguagePreference {
    pub fn resolve(self, system: Locale) -> Locale {
        match self {
            LanguagePreference::System => system,
            LanguagePreference::PtBr => Locale::PtBr,
            LanguagePreference::En => Locale::En,
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

#[cfg(test)]
thread_local! {
    static TEST_OVERRIDE: std::cell::Cell<Option<Locale>> = const { std::cell::Cell::new(None) };
}

/// Idioma em uso agora.
pub fn locale() -> Locale {
    #[cfg(test)]
    if let Some(overridden) = TEST_OVERRIDE.with(|cell| cell.get()) {
        return overridden;
    }
    Locale::from_index(CURRENT.load(Ordering::Relaxed))
}

/// Troca o idioma de tudo o que for gerado dali em diante (só o serviço de preferências chama).
pub fn set_locale(locale: Locale) {
    CURRENT.store(locale.to_index(), Ordering::Relaxed);
}

/// O texto no idioma em uso: a fonte única para escolher entre as duas versões de um texto fixo.
pub fn tr<'a>(pt_br: &'a str, en: &'a str) -> &'a str {
    match locale() {
        Locale::PtBr => pt_br,
        Locale::En => en,
    }
}

/// Testes: roda `run` com outro idioma só nesta thread (os testes rodam em paralelo; o idioma global não muda).
#[cfg(test)]
pub fn with_locale<R>(locale: Locale, run: impl FnOnce() -> R) -> R {
    let previous = TEST_OVERRIDE.with(|cell| cell.replace(Some(locale)));
    let result = run();
    TEST_OVERRIDE.with(|cell| cell.set(previous));
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_portuguese_system_opens_in_portuguese_and_the_rest_in_english() {
        assert_eq!(Locale::from_system_tag("pt-BR"), Locale::PtBr);
        assert_eq!(Locale::from_system_tag("pt-PT"), Locale::PtBr);
        assert_eq!(Locale::from_system_tag("PT"), Locale::PtBr);
        assert_eq!(Locale::from_system_tag("en-US"), Locale::En);
        assert_eq!(Locale::from_system_tag("es-ES"), Locale::En);
        assert_eq!(Locale::from_system_tag(""), Locale::En);
    }

    #[test]
    fn preference_follows_the_system_or_fixes_a_language() {
        assert_eq!(LanguagePreference::System.resolve(Locale::En), Locale::En);
        assert_eq!(LanguagePreference::PtBr.resolve(Locale::En), Locale::PtBr);
        assert_eq!(LanguagePreference::En.resolve(Locale::PtBr), Locale::En);
    }

    #[test]
    fn keys_are_the_persisted_contract() {
        assert_eq!(serde_json::to_string(&Locale::PtBr).unwrap(), "\"pt-BR\"");
        assert_eq!(serde_json::to_string(&LanguagePreference::System).unwrap(), "\"system\"");
        assert_eq!(serde_json::from_str::<LanguagePreference>("\"en\"").unwrap(), LanguagePreference::En);
    }

    #[test]
    fn tr_picks_the_text_of_the_language_in_use() {
        assert_eq!(with_locale(Locale::En, || tr("Olá", "Hello")), "Hello");
        assert_eq!(with_locale(Locale::PtBr, || tr("Olá", "Hello")), "Olá");
    }
}
