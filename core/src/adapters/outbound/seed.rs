use crate::domain::locale::tr;
use crate::domain::agent::{AgentAppearance, AgentProfile, AgentRole, DEFAULT_AGENT_MODEL, DEFAULT_AGENT_PROVIDER};

/// Agentes padrão: o Assistente (geral, fora da fila) e a fila obrigatória de orquestração, na ordem inicial.
/// Ids e símbolos são contrato persistido: não renomear. Nome, descrição e instruções saem no idioma em uso (não são
/// gravados), por isso o núcleo chama esta função a cada leitura.
pub fn default_agents() -> Vec<AgentProfile> {
    let agent = |id: &str, role: AgentRole, name: &str, description: &str, system_prompt: &str, glyph: &str, color: &str| AgentProfile {
        id: id.into(),
        name: name.into(),
        description: description.into(),
        system_prompt: system_prompt.into(),
        provider_id: DEFAULT_AGENT_PROVIDER.into(),
        model: DEFAULT_AGENT_MODEL.into(),
        appearance: AgentAppearance { glyph: glyph.into(), color: color.into() },
        role,
        models: vec![],
        uses_global_model: false,
        own_models: vec![],
        extra_instructions: String::new(),
        max_extra_instructions: 0,
        capabilities: vec![],
        max_models: 0,
        stage: None,
        is_built_in: true,
        is_orchestrated: role.is_orchestrated(),
    };
    vec![
        agent("assistant", AgentRole::General, tr("Assistente", "Assistant"), tr("Conversa geral com qualquer modelo, sem delegar", "General chat with any model, without delegating"),
            tr("Você é um assistente útil e objetivo.", "You are a helpful, straightforward assistant."), "message", "#2F81F7"),
        agent("planner", AgentRole::Planner, tr("Planejador", "Planner"), tr("Quebra objetivos em tarefas e delega", "Breaks goals into tasks and delegates"),
            tr("Você é um planejador: decomponha o objetivo em passos claros e indique qual agente executa cada um.",
               "You are a planner: break the goal down into clear steps and say which agent carries out each one."), "check", "#8250DF"),
        agent("developer", AgentRole::Developer, tr("Desenvolvedor", "Developer"), tr("Implementa código seguindo o padrão do projeto", "Implements code following the project's conventions"),
            tr("Você é um desenvolvedor sênior: escreva código limpo, testado e alinhado à arquitetura existente.",
               "You are a senior developer: write clean, tested code aligned with the existing architecture."), "code", "#1A7F37"),
        // Antes do Revisor: o painel de juízes (várias chamadas de LLM) só avalia o que já passou nos testes, com as evidências deles.
        agent("tester", AgentRole::Tester, tr("Testador", "Tester"),
            tr("Testa o que foi implementado; com Claude, testa visualmente no Chrome", "Tests what was implemented; with Claude, tests visually in Chrome"),
            tr("Você é um testador: confira se a tarefa foi implementada como pedido, escreva e rode testes que cubram regras e \
                cenários limítrofes e relate as evidências. Quando puder usar o navegador, teste visualmente o fluxo.",
               "You are a tester: check that the task was implemented as requested, write and run tests that cover the rules and \
                edge cases, and report the evidence. When you can use the browser, test the flow visually."), "test-pipe", "#BF3989"),
        agent("reviewer", AgentRole::Reviewer, tr("Revisor", "Reviewer"),
            tr("Painel de juízes: LLMs debatem se ficou bem implementado", "Panel of judges: LLMs debate whether it was implemented well"),
            tr("Você é um juiz de code review rigoroso: aponte bugs, riscos de retrocompatibilidade e duplicações, \
                conteste os argumentos dos outros juízes e dê um veredito fundamentado.",
               "You are a strict code review judge: point out bugs, backward-compatibility risks and duplication, \
                challenge the other judges' arguments and give a well-founded verdict."), "search", "#BF8700"),
        // Por último e só no botão Publicar: o Desenvolvedor fica com o código, e a publicação ganha o seu próprio histórico.
        agent("publisher", AgentRole::Publisher, tr("Publicador", "Publisher"),
            tr("Publica o trabalho aprovado: commit, push, MR e comentário no YouTrack", "Publishes the approved work: commit, push, MR and YouTrack comment"),
            tr("Você é o publicador: leva o trabalho aprovado para o GitLab e o YouTrack sem alterar o código, seguindo à risca \
                o padrão de commit, de merge request e de comentário do projeto.",
               "You are the publisher: you take the approved work to GitLab and YouTrack without changing the code, strictly \
                following the project's commit, merge request and comment conventions."), "rocket", "#0969DA"),
    ]
}
