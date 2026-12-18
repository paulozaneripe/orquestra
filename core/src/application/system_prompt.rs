//! Montagem do prompt de sistema: fonte única da ordem das partes que todo modelo recebe.
use crate::application::response_format::response_format_guide;
use crate::domain::locale::tr;

/// Título da seção com o AGENTS.md do usuário dentro do prompt de sistema.
fn agents_md_heading() -> &'static str {
    tr("# Instruções do usuário (AGENTS.md)", "# User instructions (AGENTS.md)")
}

/// Pedido do usuário (11/12) para toda LLM: o que sai em nome dele não leva a assinatura de quem escreveu.
pub fn no_self_attribution() -> &'static str {
    tr(
        "# Autoria\n\
O que você escreve no git, no GitLab, no GitHub ou no YouTrack sai em nome do usuário. Em mensagens de commit, títulos e descrições de \
merge request e comentários no YouTrack, nunca se cite nem se identifique como IA, modelo, autor ou coautor: nada de linhas \
como `Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>`, `Generated with ...`, `🤖` ou outra assinatura de ferramenta, \
mesmo que o padrão de alguma ferramenta as acrescente.",
        "# Authorship\n\
What you write in git, GitLab, GitHub or YouTrack goes out in the user's name. In commit messages, merge request titles and \
descriptions and YouTrack comments, never mention or identify yourself as an AI, model, author or co-author: no lines \
like `Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>`, `Generated with ...`, `🤖` or any other tool signature, \
even if some tool's convention adds them.",
    )
}

/// Idioma das respostas: o que o usuário escolheu no app. O que vai para o repositório segue o padrão do projeto.
fn language_instruction() -> &'static str {
    tr(
        "# Idioma\n\
Responda ao usuário em português do Brasil. Commits, merge requests, comentários no YouTrack e o código seguem o idioma \
e o padrão do repositório e do AGENTS.md.",
        "# Language\n\
Reply to the user in English. Commits, merge requests, YouTrack comments and code follow the language and conventions \
of the repository and of AGENTS.md.",
    )
}

/// Papel do agente, depois o AGENTS.md (global ou do provedor), o idioma, a regra de autoria e por fim os formatos que o
/// chat desenha. Partes vazias são omitidas.
pub fn build_system_prompt(agent_role: &str, agents_md: &str) -> String {
    let agents_md = agents_md.trim();
    let sections = [
        agent_role.trim().to_string(),
        if agents_md.is_empty() { String::new() } else { format!("{}\n{agents_md}", agents_md_heading()) },
        language_instruction().to_string(),
        no_self_attribution().to_string(),
        response_format_guide().to_string(),
    ];
    sections.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::locale::{with_locale, Locale};

    #[test]
    fn role_then_agents_md_then_language_then_authorship_then_formats() {
        let prompt = build_system_prompt("Você planeja features.", "Responda em português.");
        let role = prompt.find("Você planeja").unwrap();
        let agents_md = prompt.find(agents_md_heading()).unwrap();
        let language = prompt.find(language_instruction()).unwrap();
        let authorship = prompt.find(no_self_attribution()).unwrap();
        let formats = prompt.find(response_format_guide()).unwrap();
        assert!(role < agents_md && agents_md < language && language < authorship && authorship < formats);
        assert!(no_self_attribution().contains("Co-Authored-By"));
        assert!(prompt.contains("Responda em português."));
    }

    #[test]
    fn empty_parts_are_left_out() {
        assert_eq!(
            build_system_prompt("  ", ""),
            format!("{}\n\n{}\n\n{}", language_instruction(), no_self_attribution(), response_format_guide())
        );
        assert!(!build_system_prompt("Papel", "  ").contains(agents_md_heading()));
    }

    #[test]
    fn in_english_the_whole_prompt_asks_for_english_replies() {
        let prompt = with_locale(Locale::En, || build_system_prompt("You plan features.", ""));
        assert!(prompt.contains("Reply to the user in English."));
        assert!(prompt.contains("# Authorship") && prompt.contains("# Formats this chat renders"));
        assert!(!prompt.contains("Responda"));
    }
}
