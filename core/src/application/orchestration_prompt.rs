//! O que cada agente da fila recebe: a instrução da etapa (somada ao papel dele) e a conversa vista por ele.
use std::collections::BTreeMap;

use crate::application::ports::{Binary, ContentBlock, LlmProvider, PromptMessage};
use crate::application::prompt_history::attachment_block;
use crate::domain::conversation::{Message, MessageStatus, Role};
use crate::domain::locale::{locale, tr, Locale};
use crate::domain::orchestration::{
    blocker_marker, plan_marker, result_marker, verdict_marker, BlockerMarker, PlanMarker, ResultMarker, StepKind, VerdictMarker,
};
use crate::domain::queue::{PlanApproval, ResultApproval};
use crate::domain::repository::{LocalRepository, RunRepository, WorkCopyState, REPOSITORIES_BLOCK};
use crate::domain::setup::IntegrationKind;

/// Início da instrução da etapa no prompt de sistema (a demonstração reconhece por ele que está numa fila), em português e
/// em inglês.
pub const ORCHESTRATION_HEADING: &str = "# Orquestração";
pub const ORCHESTRATION_HEADING_EN: &str = "# Orchestration";

pub fn orchestration_heading() -> &'static str {
    tr(ORCHESTRATION_HEADING, ORCHESTRATION_HEADING_EN)
}

/// Turno final quando a conversa termina numa resposta do próprio agente (ex.: o juiz que votou por último na
/// avaliação): o pedido às CLIs termina sempre com a vez do usuário. Em português e em inglês.
pub const YOUR_TURN: &str = "Sua vez: siga a instrução da sua etapa.";
pub const YOUR_TURN_EN: &str = "Your turn: follow the instruction for your step.";

pub fn your_turn() -> &'static str {
    tr(YOUR_TURN, YOUR_TURN_EN)
}

/// Aprovar o plano não deixa mensagem na conversa: sem este aviso, o Desenvolvedor lê o plano como ainda pendente e
/// espera a aprovação em vez de implementar (visto no teste real com o Codex, 10/12). Vale também para o plano que a fila
/// aprovou sozinha (`PlanApproval`).
const PLAN_ALREADY_APPROVED_PT_BR: &str = "Se houver plano, ele já foi aprovado: implemente agora, sem pedir nem esperar outra aprovação.";
const PLAN_ALREADY_APPROVED_EN: &str =
    "If there is a plan, it has already been approved: implement it now, without asking for or waiting for another approval.";

fn plan_already_approved() -> &'static str {
    tr(PLAN_ALREADY_APPROVED_PT_BR, PLAN_ALREADY_APPROVED_EN)
}

/// O que todo plano tem, antes da regra de aprovação da fila.
const PLAN_CONTENT_PT_BR: &str = "Escreva o plano para atender ao pedido: passos numerados, partes do código afetadas, riscos e como \
verificar.";
const PLAN_CONTENT_EN: &str =
    "Write the plan to fulfill the request: numbered steps, affected parts of the code, risks and how to verify.";

fn plan_content() -> &'static str {
    tr(PLAN_CONTENT_PT_BR, PLAN_CONTENT_EN)
}

/// Integrações citadas numa frase, na ordem dada: "no GitLab, no GitHub ou no YouTrack" (com o artigo ou a contração pedidos)
/// ou, em inglês, "GitLab, GitHub or YouTrack".
fn spoken_integrations(kinds: &[IntegrationKind], pt_article: &str, alternative: bool) -> String {
    let names: Vec<String> = kinds
        .iter()
        .map(|kind| match locale() {
            Locale::PtBr => format!("{pt_article} {}", kind.label()),
            Locale::En => kind.label().to_string(),
        })
        .collect();
    let conjunction = match (locale(), alternative) {
        (Locale::PtBr, false) => "e",
        (Locale::PtBr, true) => "ou",
        (Locale::En, false) => "and",
        (Locale::En, true) => "or",
    };
    match names.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} {conjunction} {last}", rest.join(", ")),
    }
}

/// Hosts de código conectados, na ordem da tela; sem nenhum (não acontece depois da configuração), os dois.
fn connected_code_hosts(integrations: &[IntegrationKind]) -> Vec<IntegrationKind> {
    let hosts: Vec<IntegrationKind> = IntegrationKind::CODE_HOSTS.into_iter().filter(|kind| integrations.contains(kind)).collect();
    if hosts.is_empty() { IntegrationKind::CODE_HOSTS.to_vec() } else { hosts }
}

/// Ferramentas do servidor orquestra e a aprovação do usuário, para todo agente da fila. Cita só as integrações conectadas:
/// o agente não recebe as ferramentas das outras.
fn tools_and_approval(integrations: &[IntegrationKind]) -> String {
    let has = |kind| integrations.contains(&kind);
    let (gitlab, github) = (has(IntegrationKind::Gitlab), has(IntegrationKind::Github));
    let mut lookups = Vec::new();
    match (gitlab, github) {
        (true, true) => lookups.push(tr(
            "o GitLab e o GitHub (merge requests, que no GitHub são os pull requests, diffs, arquivos, pipelines)",
            "GitLab and GitHub (merge requests, which are pull requests on GitHub, diffs, files, pipelines)",
        )),
        (true, false) => {
            lookups.push(tr("o GitLab (merge requests, diffs, arquivos, pipelines)", "GitLab (merge requests, diffs, files, pipelines)"))
        }
        (false, true) => {
            lookups.push(tr("o GitHub (pull requests, diffs, arquivos, pipelines)", "GitHub (pull requests, diffs, files, pipelines)"))
        }
        (false, false) => {}
    }
    if has(IntegrationKind::Youtrack) {
        lookups.push(tr("o YouTrack (tarefas, comentários)", "YouTrack (issues, comments)"));
    }
    let prefixes = match (gitlab, github) {
        (true, true) => tr(
            ": as do GitLab começam com gitlab_ e as do GitHub com github_, e cada repositório usa as do host dele",
            ": the GitLab ones start with gitlab_ and the GitHub ones with github_, and each repository uses the ones of its host",
        ),
        (true, false) => tr(": as do GitLab começam com gitlab_", ": the GitLab ones start with gitlab_"),
        (false, true) => tr(": as do GitHub começam com github_", ": the GitHub ones start with github_"),
        (false, false) => "",
    };
    let threads = if gitlab || github {
        tr(
            " Apontamentos de revisão num MR (threads) se respondem dentro da thread (reply_to_merge_request_discussion) e, tratados, \
             se resolvem (resolve_merge_request_discussion); não abra um comentário solto para isso.",
            " Review comments on an MR (threads) are answered inside the thread (reply_to_merge_request_discussion) and, once \
             addressed, resolved (resolve_merge_request_discussion); don't open a standalone comment for that.",
        )
    } else {
        ""
    };
    let lookup = match (lookups.is_empty(), locale()) {
        (true, _) => String::new(),
        (false, Locale::PtBr) => {
            format!("Para consultar {}, use as ferramentas do servidor orquestra{prefixes}.{threads} ", lookups.join(" e "))
        }
        (false, Locale::En) => format!("To look up {}, use the tools of the orquestra server{prefixes}.{threads} ", lookups.join(" and ")),
    };
    let changes = spoken_integrations(integrations, "no", true);
    let approval = match (changes.is_empty(), locale()) {
        (true, _) => tr(
            "Comandos e edições de arquivo podem esperar a aprovação do usuário.",
            "Commands and file edits may wait for the user's approval.",
        )
        .to_string(),
        (false, Locale::PtBr) => {
            format!("Comandos, edições de arquivo e ações que alteram algo {changes} podem esperar a aprovação do usuário.")
        }
        (false, Locale::En) => {
            format!("Commands, file edits and actions that change something in {changes} may wait for the user's approval.")
        }
    };
    format!("{lookup}{approval}")
}

/// Execução sem repositório (tarefa sem código, ou plano sem o bloco de repositórios). Sem dizer que não executar não é
/// pendência, o Testador reprovava toda volta por "falta de evidência de execução" (teste real com o Codex, 10/12).
const NO_REPOSITORY_PT_BR: &str = "Esta execução não tem repositório: os agentes têm terminal e ferramentas de arquivos, mas numa pasta \
temporária e vazia, que não é projeto nenhum. Trabalhe com texto e mostre o código em blocos. Ninguém consegue alterar um projeto nem \
rodar os testes dele, então isso não é pendência de ninguém: a verificação é feita lendo o código.";
const NO_REPOSITORY_EN: &str = "This run has no repository: the agents have a terminal and file tools, but in an empty temporary \
folder that is not any project. Work with text and show the code in blocks. Nobody can change a project or run its tests, so that is \
not anyone's open item: verification is done by reading the code.";

fn no_repository() -> &'static str {
    tr(NO_REPOSITORY_PT_BR, NO_REPOSITORY_EN)
}

/// Nas cópias isoladas: o trabalho é real, mas a entrega (commit, push e MR) ainda não é da fila. A branch é a aprovada no
/// cartão: no teste real com o Claude (10/12), o Desenvolvedor criou a branch citada no texto do plano dentro da cópia.
const IN_WORK_COPIES_PT_BR: &str = "Leia e altere os arquivos de verdade nessas pastas, e só nelas. Cada cópia já está na branch da \
tarefa, a que o usuário aprovou (pode ser diferente da citada no plano): não crie nem troque de branch. Não faça commit nem push: as \
alterações ficam na cópia para o usuário ver.";
const IN_WORK_COPIES_EN: &str = "Read and change the actual files in these folders, and only in them. Each copy is already on the task \
branch, the one the user approved (it may differ from the one mentioned in the plan): don't create or switch branches. Don't commit or \
push: the changes stay in the copy for the user to see.";

fn in_work_copies() -> &'static str {
    tr(IN_WORK_COPIES_PT_BR, IN_WORK_COPIES_EN)
}

/// Na publicação, as cópias guardam o trabalho aprovado: agora sim commit e push, sem mexer no código.
const DELIVERING_FROM_COPIES_PT_BR: &str = "Cada cópia já está na branch da tarefa, com o trabalho aprovado: \
não altere o código nem troque de branch. A identidade e a assinatura dos commits já estão configuradas no ambiente: não mude a \
configuração do git. O commit, o MR e o comentário saem em nome do usuário, sem nenhuma linha de coautoria ou assinatura de IA.";
const DELIVERING_FROM_COPIES_EN: &str = "Each copy is already on the task branch, with the approved work: don't change the code or \
switch branches. The commit identity and signing are already configured in the environment: don't change the git configuration. The \
commit, the MR and the comment go out in the user's name, without any co-authorship line or AI signature.";

fn delivering_from_copies() -> &'static str {
    tr(DELIVERING_FROM_COPIES_PT_BR, DELIVERING_FROM_COPIES_EN)
}

/// Depois da publicação confirmada: as cópias guardam o que foi publicado; quem vem depois do Publicador só lê.
const AFTER_PUBLICATION_PT_BR: &str = "A publicação já foi feita e confirmada: commit, push e o merge request de cada repositório estão no \
host dele (o link está na resposta do Publicador). Leia o que precisar nessas pastas, sem alterar o código, sem commit e sem push: \
o que você fizer parte do que já foi publicado.";
const AFTER_PUBLICATION_EN: &str = "Publishing has already been done and confirmed: the commit, the push and the merge request of each \
repository are on its host (the link is in the Publisher's reply). Read what you need in these folders, without changing the code, \
without committing and without pushing: whatever you do builds on what has already been published.";

fn after_publication() -> &'static str {
    tr(AFTER_PUBLICATION_PT_BR, AFTER_PUBLICATION_EN)
}

/// Quem resolve um bloqueio lê as cópias para decidir; quem altera é o Desenvolvedor, quando a execução voltar a ele.
const READING_COPIES_FOR_BLOCKER_PT_BR: &str = "Leia o que precisar nessas pastas para decidir, sem alterar nada: quem altera é o \
Desenvolvedor, quando a implementação voltar para ele.";
const READING_COPIES_FOR_BLOCKER_EN: &str = "Read what you need in these folders to decide, without changing anything: the Developer \
makes the changes, when the implementation goes back to them.";

fn reading_copies_for_blocker() -> &'static str {
    tr(READING_COPIES_FOR_BLOCKER_PT_BR, READING_COPIES_FOR_BLOCKER_EN)
}

/// Quem o usuário escolheu para resolver um bloqueio faz nas cópias o que a mensagem dele pede (ex.: o Publicador publica um
/// repositório de que o Desenvolvedor depende); o resto da implementação continua com o Desenvolvedor.
const ACTING_ON_COPIES_FOR_BLOCKER_PT_BR: &str = "Faça nessas pastas só o que a mensagem do usuário pede para destravar o Desenvolvedor; \
o resto da implementação continua com ele. Commit e push, se pedidos, saem em nome do usuário: a identidade e a assinatura já estão \
configuradas no ambiente, não mude a configuração do git e não acrescente linha de coautoria ou assinatura de IA.";
const ACTING_ON_COPIES_FOR_BLOCKER_EN: &str = "In these folders, do only what the user's message asks to unblock the Developer; the rest \
of the implementation stays with them. Commits and pushes, if asked, go out in the user's name: the identity and signing are already \
configured in the environment, don't change the git configuration and don't add any co-authorship line or AI signature.";

fn acting_on_copies_for_blocker() -> &'static str {
    tr(ACTING_ON_COPIES_FOR_BLOCKER_PT_BR, ACTING_ON_COPIES_FOR_BLOCKER_EN)
}

/// O Testador com o Chrome do usuário: como testar visualmente sem mexer no que é do usuário.
const BROWSER_TESTING_PT_BR: &str = "Você tem o Chrome do usuário (ferramentas mcp__claude-in-chrome__) para testar visualmente: quando a \
    mudança tiver interface, abra o app numa aba nova, percorra o fluxo e relate o que viu (inclusive os erros do console). Não \
    mexa nas abas que já estavam abertas, não entre em contas nem digite senhas, e não envie, publique ou compre nada. Se houver \
    vários Chrome conectados, liste-os (list_connected_browsers) e selecione o deste computador (select_browser), sem perguntar \
    ao usuário. Se a extensão não responder, siga o teste sem o navegador e diga isso.";
const BROWSER_TESTING_EN: &str = "You have the user's Chrome (mcp__claude-in-chrome__ tools) for visual testing: when the change has a \
    user interface, open the app in a new tab, go through the flow and report what you saw (including console errors). Don't touch the \
    tabs that were already open, don't sign in to accounts or type passwords, and don't send, publish or buy anything. If several \
    Chrome browsers are connected, list them (list_connected_browsers) and select the one on this computer (select_browser), without \
    asking the user. If the extension doesn't respond, carry on testing without the browser and say so.";

fn browser_testing() -> &'static str {
    tr(BROWSER_TESTING_PT_BR, BROWSER_TESTING_EN)
}

/// Aviso no fim de uma resposta parada no meio: os outros agentes não a tomam como trabalho concluído.
const INTERRUPTED_REPLY_PT_BR: &str = "(resposta interrompida antes do fim)";
const INTERRUPTED_REPLY_EN: &str = "(reply interrupted before the end)";

fn interrupted_reply() -> &'static str {
    tr(INTERRUPTED_REPLY_PT_BR, INTERRUPTED_REPLY_EN)
}

/// Onde o agente está na execução.
pub struct StageContext<'a> {
    pub queue_name: &'a str,
    /// Nomes dos agentes da execução, na ordem.
    pub sequence: &'a [String],
    /// Posição do agente em `sequence`.
    pub position: usize,
    pub step: StepKind,
    /// Voltas ao Desenvolvedor já feitas (na implementação, diz se é uma correção) e o limite da execução.
    pub developer_returns: u8,
    pub max_developer_returns: u8,
    /// Nome de quem resolve os bloqueios do Desenvolvedor nesta execução (`None`: um bloqueio para a execução).
    pub blocker_resolver: Option<&'a str>,
    /// Juízes do painel (avaliação e debate).
    pub judge_count: usize,
    /// Repositórios da execução: os do plano (ou herdados) para o Planejador; com a cópia aberta para os demais.
    pub repositories: &'a [RunRepository],
    /// Projetos do GitLab com pasta local, que o Planejador pode escolher (vazio nas outras etapas).
    pub local_projects: &'a [LocalRepository],
    /// O agente vem depois do Publicador, com a publicação já confirmada.
    pub is_after_publication: bool,
    /// O agente tem o Chrome do usuário para testar visualmente (o Testador com Claude).
    pub uses_browser: bool,
    /// Quando a fila pede ao usuário a aprovação do plano (muda o que o Planejador escreve no fim).
    pub plan_approval: PlanApproval,
    /// Quando a fila pede ao usuário a aprovação do resultado deste agente nesta vez (`Never` nas etapas sem essa parada).
    pub result_approval: ResultApproval,
    /// Na resolução de um bloqueio: o usuário escolheu este agente para resolvê-lo, com a mensagem dele (age no que ela pede).
    pub resolver_chosen_by_user: bool,
    /// Integrações conectadas, na ordem da tela: o roteiro só cita estas (as ferramentas das outras não chegam ao agente).
    pub integrations: &'a [IntegrationKind],
    /// Os limites deste pedido: só parte da fila (sem publicar) e só consulta (sem alterar arquivos).
    pub limits: RequestLimits,
}

/// O que o usuário limitou no pedido: as ferramentas já recusam o que passa disso; o roteiro avisa para o agente não tentar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RequestLimits {
    /// Pedido para parte da fila (`RequestScope`): não publica.
    pub is_scoped: bool,
    /// Pedido só de consulta (`Run::read_only`): não altera arquivos.
    pub is_read_only: bool,
}

/// O aviso dos limites do pedido; vazio sem limites.
fn limits_rule(limits: RequestLimits) -> &'static str {
    match (limits.is_read_only, limits.is_scoped) {
        (true, _) => tr(
            "\n\nEste pedido é só de consulta: leia, investigue e responda, sem alterar arquivos nem rodar comandos que mudem algo \
             (as ferramentas recusam), e sem commit nem publicação.",
            "\n\nThis request is read-only: read, investigate and answer, without changing files or running commands that change \
             anything (the tools refuse them), and without commit or publishing.",
        ),
        (false, true) => tr(
            "\n\nEste pedido é só para parte da fila e não publica: não faça commit, push nem MR (as ferramentas recusam).",
            "\n\nThis request is for part of the queue only and doesn't publish: don't commit, push or open an MR (the tools \
             refuse them).",
        ),
        (false, false) => "",
    }
}

/// Cópias abertas, que os agentes depois do Planejador recebem.
fn open_copies<'a>(context: &'a StageContext) -> Vec<(&'a RunRepository, &'a str)> {
    context
        .repositories
        .iter()
        .filter(|repository| repository.copy_state == WorkCopyState::Open)
        .filter_map(|repository| Some((repository, repository.work_copy.as_deref()?)))
        .collect()
}

/// Onde o agente trabalha: as cópias isoladas (depois do plano), a escolha dos repositórios (Planejador) ou nenhum repositório.
fn workspace_note(context: &StageContext) -> String {
    if context.step == StepKind::Plan {
        return planner_repositories(context);
    }
    let copies = open_copies(context);
    let tools = tools_and_approval(context.integrations);
    if copies.is_empty() {
        return format!("{} {tools}", no_repository());
    }
    let list: Vec<String> = copies.iter().map(|(repository, folder)| format!("- {}: {folder} (branch {})", repository.project, repository.branch)).collect();
    let rules = match context.step {
        StepKind::Delivery => delivering_from_copies(),
        _ if context.is_after_publication => after_publication(),
        StepKind::BlockerResolution if context.resolver_chosen_by_user => acting_on_copies_for_blocker(),
        StepKind::BlockerResolution => reading_copies_for_blocker(),
        _ => in_work_copies(),
    };
    match locale() {
        Locale::PtBr => format!(
            "Você trabalha nas cópias isoladas dos repositórios desta tarefa (git worktree, cada uma na sua branch); a pasta atual é a \
             primeira:\n{}\n{rules} {tools}",
            list.join("\n")
        ),
        Locale::En => format!(
            "You work in the isolated copies of this task's repositories (git worktree, each on its own branch); the current folder is \
             the first one:\n{}\n{rules} {tools}",
            list.join("\n")
        ),
    }
}

/// Como o Planejador escolhe os repositórios: o bloco do plano, os projetos com pasta local e os da execução anterior.
fn planner_repositories(context: &StageContext) -> String {
    let tools = tools_and_approval(context.integrations);
    // Só os hosts conectados: um projeto de host desconectado não teria como abrir o MR.
    let hosts = connected_code_hosts(context.integrations);
    let local: Vec<String> = context
        .local_projects
        .iter()
        .filter_map(|repository| {
            let host = repository.code_host.filter(|host| hosts.contains(host))?;
            Some(format!("- {} ({}): {}", repository.project.as_deref()?, host.tool_prefix(), repository.path))
        })
        .collect();
    let host_ids: Vec<&str> = hosts.iter().map(|host| host.tool_prefix()).collect();
    let (example_host, host_ids) = (host_ids[0], host_ids.join(tr(" ou ", " or ")));
    let on_hosts = spoken_integrations(&hosts, "no", true);
    let local = match (local.is_empty(), locale()) {
        (true, Locale::PtBr) => "Nenhum projeto tem pasta local ainda: o projeto escolhido é clonado quando o usuário aprova o plano.".to_string(),
        (true, Locale::En) => "No project has a local folder yet: the chosen project is cloned when the user approves the plan.".to_string(),
        (false, Locale::PtBr) => format!("Projetos com pasta local (você pode lê-los para planejar, sem alterar nada):\n{}", local.join("\n")),
        (false, Locale::En) => format!("Projects with a local folder (you can read them to plan, without changing anything):\n{}", local.join("\n")),
    };
    let current = if context.repositories.is_empty() {
        String::new()
    } else {
        let list: Vec<String> = context.repositories.iter().map(|r| format!("- {} (branch {})", r.project, r.branch)).collect();
        match locale() {
            Locale::PtBr => format!(
                "\n\nRepositórios atuais desta conversa (de um plano anterior): para continuar neles, repita-os no bloco com as mesmas \
                 branches, a menos que o pedido peça outra coisa:\n{}",
                list.join("\n")
            ),
            Locale::En => format!(
                "\n\nCurrent repositories of this conversation (from a previous plan): to continue in them, repeat them in the block \
                 with the same branches, unless the request asks for something else:\n{}",
                list.join("\n")
            ),
        }
    };
    match locale() {
        Locale::PtBr => format!(
            "{tools}\n\n## Repositórios da tarefa\nSe o pedido envolve código, escolha os repositórios da tarefa (um ou \
             mais, ex.: backend e frontend) e declare-os no plano com um bloco ```{REPOSITORIES_BLOCK} contendo JSON, antes de uma \
             eventual pergunta:\n```{REPOSITORIES_BLOCK}\n[{{\"project\": \"grupo/projeto\", \"branch\": \"nome-da-branch\", \"base\": \
             \"branch-de-origem\", \"host\": \"{example_host}\"}}]\n```\n- project: o caminho do projeto {on_hosts}; um projeto sem \
             pasta local é clonado ao aprovar.\n- host: {host_ids}, onde o projeto fica (o dos projetos com pasta local \
             aparece entre parênteses na lista abaixo).\n\
             - branch: a branch de trabalho, seguindo a convenção de nomes das instruções gerais, se houver; uma branch que já existe é \
             usada como está.\n- base: de onde parte uma branch nova (sem base, a principal do remote).\nAprovado o plano, cada \
             repositório ganha uma cópia isolada (git worktree), já na branch, onde os próximos agentes trabalham: não ponha nos passos \
             criar ou trocar de branch. Sem código na tarefa, não inclua o bloco.\n\n{local}{current}"
        ),
        Locale::En => format!(
            "{tools}\n\n## Task repositories\nIf the request involves code, choose the task repositories (one or more, e.g. \
             backend and frontend) and declare them in the plan with a ```{REPOSITORIES_BLOCK} block containing JSON, before any \
             question:\n```{REPOSITORIES_BLOCK}\n[{{\"project\": \"group/project\", \"branch\": \"branch-name\", \"base\": \
             \"source-branch\", \"host\": \"{example_host}\"}}]\n```\n- project: the project path on {on_hosts}; a project without a \
             local folder is cloned on approval.\n- host: {host_ids}, where the project lives (for projects with a local \
             folder it is shown in parentheses in the list below).\n\
             - branch: the working branch, following the naming convention of the general instructions, if any; a branch that already \
             exists is used as is.\n- base: where a new branch starts from (without base, the remote's main branch).\nOnce the plan is \
             approved, each repository gets an isolated copy (git worktree), already on the branch, where the next agents work: don't \
             put creating or switching branches in the steps. If the task has no code, don't include the block.\n\n{local}{current}"
        ),
    }
}

/// Publicação: commit, push e MR de cada cópia e, com o YouTrack conectado, o comentário na tarefa, no padrão das instruções
/// gerais (AGENTS.md) ou, sem ele, no do repositório.
fn delivery_task(context: &StageContext) -> String {
    let has_youtrack = context.integrations.contains(&IntegrationKind::Youtrack);
    let hosts = connected_code_hosts(context.integrations);
    let host_prefixes: Vec<String> = hosts.iter().map(|host| format!("{}_", host.tool_prefix())).collect();
    let host_prefixes = host_prefixes.join(tr(" ou ", " or "));
    let pull_request = if context.integrations.contains(&IntegrationKind::Github) {
        tr(" (no GitHub, o pull request)", " (on GitHub, the pull request)")
    } else {
        ""
    };
    let targets: Vec<String> = open_copies(context)
        .iter()
        .map(|(repository, _)| match locale() {
            Locale::PtBr => {
                let target = repository
                    .base_branch
                    .as_deref()
                    .map_or_else(|| "a branch padrão do projeto".to_string(), |base| format!("a branch {base}"));
                format!("- {} ({}): da branch {} para {target}", repository.project, repository.code_host.label(), repository.branch)
            }
            Locale::En => {
                let target =
                    repository.base_branch.as_deref().map_or_else(|| "the project's default branch".to_string(), |base| format!("branch {base}"));
                format!("- {} ({}): from branch {} to {target}", repository.project, repository.code_host.label(), repository.branch)
            }
        })
        .collect();
    match locale() {
        Locale::PtBr => format!(
            "O trabalho foi aprovado e agora é publicado. Em cada cópia, nesta ordem:\n\
             1. Confira o que mudou (git status e git diff) e inclua só as alterações da tarefa.\n\
             2. Faça o commit (um por conjunto lógico de mudança) no padrão de commit das instruções gerais (AGENTS.md); sem padrão \
             lá, siga o dos commits recentes do repositório (git log).\n\
             3. Envie a branch com git push -u origin <branch>. Nunca force o push: recusado ou com conflito, pare e explique o erro.\n\
             4. Abra o merge request{pull_request} com a ferramenta create_merge_request do host do repositório \
             ({host_prefixes}, conforme a lista abaixo), com título e descrição no padrão das instruções \
             gerais (AGENTS.md); sem padrão lá, um título objetivo e uma descrição com o problema, a solução, os impactos e como testar:\n{}\n\
             Se a descrição pedir os links dos MRs, abra todos primeiro (o link só existe depois de criado) e depois complete a \
             descrição de cada um com update_merge_request. Se a branch já tiver MR aberto, não abra outro.\n{}",
            targets.join("\n"),
            if has_youtrack {
                "5. Se a tarefa tiver uma chave do YouTrack (no pedido, no plano ou na branch), comente nela com a ferramenta \
                 add_issue_comment do YouTrack, no padrão de comentário das instruções gerais (AGENTS.md); sem padrão lá, os links \
                 dos MRs e um resumo do problema e da solução. Se a tarefa já tiver esse comentário, não comente de novo.\n\
                 Termine com o link de cada MR e diga se comentou no YouTrack."
            } else {
                "Termine com o link de cada MR."
            }
        ),
        Locale::En => format!(
            "The work was approved and is now being published. In each copy, in this order:\n\
             1. Check what changed (git status and git diff) and include only the task's changes.\n\
             2. Commit (one commit per logical set of changes) following the commit convention of the general instructions \
             (AGENTS.md); if there is none there, follow the one of the repository's recent commits (git log).\n\
             3. Push the branch with git push -u origin <branch>. Never force push: if it is rejected or has conflicts, stop and \
             explain the error.\n\
             4. Open the merge request{pull_request} with the create_merge_request tool of the repository's host \
             ({host_prefixes}, as listed below), with a title and description following the \
             convention of the general instructions (AGENTS.md); if there is none there, an objective title and a description with the \
             problem, the solution, the impacts and how to test:\n{}\n\
             If the description asks for the MR links, open all of them first (a link only exists once the MR is created) and then \
             complete each one's description with update_merge_request. If the branch already has an open MR, don't open another.\n{}",
            targets.join("\n"),
            if has_youtrack {
                "5. If the task has a YouTrack key (in the request, the plan or the branch), comment on that issue with the YouTrack \
                 add_issue_comment tool, following the comment convention of the general instructions (AGENTS.md); if there is none \
                 there, the MR links and a summary of the problem and the solution. If the issue already has that comment, don't comment \
                 again.\n\
                 End with the link of each MR and say whether you commented on YouTrack."
            } else {
                "End with the link of each MR."
            }
        ),
    }
}

/// O usuário falou com o Publicador depois da publicação confirmada (ex.: tratar as threads da revisão do MR, enviar uma
/// correção): ele atende ao pedido sem refazer a publicação.
fn published_follow_up_task(has_youtrack: bool) -> String {
    let (published, no_new_comment) = if has_youtrack {
        (
            tr(" e a tarefa do YouTrack já foi comentada", " and the YouTrack issue has already been commented on"),
            tr(" nem comente de novo no YouTrack", " or comment on YouTrack again"),
        )
    } else {
        ("", "")
    };
    tr(
        "A publicação desta tarefa já foi feita e confirmada: o merge request de cada repositório está aberto no host \
         dele{published}. O usuário falou com você depois disso: atenda ao pedido da última mensagem dele.\n\
         - Alterações novas nas cópias (de uma correção depois do MR): confira com git status e git diff, faça o commit no mesmo \
         padrão e envie com git push na mesma branch, que o MR aberto recebe. Nunca force o push.\n\
         - Threads de revisão do MR: liste com list_merge_request_discussions (only_unresolved), responda cada uma dentro dela com \
         reply_to_merge_request_discussion (o que foi feito, com o commit, ou por que não se aplica) e resolva com \
         resolve_merge_request_discussion as que ficaram tratadas.\n\
         Não abra outro MR{no_new_comment}, salvo se o usuário pedir. Termine dizendo o que fez em cada MR.",
        "Publishing of this task has already been done and confirmed: the merge request of each repository is open on its \
         host{published}. The user spoke to you after that: fulfill the request in their last message.\n\
         - New changes in the copies (from a fix after the MR): check them with git status and git diff, commit following the same \
         convention and push with git push to the same branch, which the open MR picks up. Never force push.\n\
         - MR review threads: list them with list_merge_request_discussions (only_unresolved), answer each one inside it with \
         reply_to_merge_request_discussion (what was done, with the commit, or why it doesn't apply) and resolve the ones that were \
         addressed with resolve_merge_request_discussion.\n\
         Don't open another MR{no_new_comment}, unless the user asks. End by saying what you did in each MR.",
    )
    .replace("{published}", published)
    .replace("{no_new_comment}", no_new_comment)
}

/// O plano conforme a aprovação da fila: o usuário aprova, a fila aprova sozinha sem dúvidas (o Planejador diz se tem, na
/// última linha) ou sempre.
fn plan_task(approval: PlanApproval) -> String {
    let content = plan_content();
    let PlanMarker { prefix, ready, doubts } = plan_marker();
    match (approval, locale()) {
        (PlanApproval::Always, Locale::PtBr) => format!(
            "{content} O usuário aprova o plano (ou pede ajuste) antes de qualquer implementação: não implemente. Se precisar \
             de uma decisão do usuário, pergunte no fim do plano e diga qual opção você recomenda: a resposta chega como ajuste e \
             você refaz o plano; se ele aprovar sem responder, vale a recomendada. Não termine dizendo que vai aguardar a \
             aprovação: o app mostra ao usuário os botões de aprovar e de ajustar."
        ),
        (PlanApproval::Always, Locale::En) => format!(
            "{content} The user approves the plan (or asks for adjustments) before any implementation: don't implement. If you \
             need a decision from the user, ask at the end of the plan and say which option you recommend: the answer arrives as an \
             adjustment and you redo the plan; if they approve without answering, the recommended option holds. Don't end by saying \
             you will wait for approval: the app shows the user the approve and adjust buttons."
        ),
        (PlanApproval::WhenInDoubt, Locale::PtBr) => format!(
            "{content} Não implemente: sem decisões para o usuário, a fila aprova o plano sozinha e o Desenvolvedor começa em \
             seguida. Se precisar de uma decisão que só o usuário pode tomar, pergunte no fim do plano e diga qual opção você \
             recomenda: a fila para, a resposta chega como ajuste e você refaz o plano; se ele aprovar sem responder, vale a \
             recomendada. O que você resolve lendo o pedido ou o código não é pergunta. Termine com uma linha exatamente assim: \
             `{prefix} {ready}` (sem perguntas ao usuário) ou `{prefix} {doubts}` (com perguntas); \
             sem essa linha, a fila espera o usuário."
        ),
        (PlanApproval::WhenInDoubt, Locale::En) => format!(
            "{content} Don't implement: with no decisions for the user, the queue approves the plan by itself and the Developer \
             starts right away. If you need a decision only the user can make, ask at the end of the plan and say which option you \
             recommend: the queue stops, the answer arrives as an adjustment and you redo the plan; if they approve without answering, \
             the recommended option holds. What you can settle by reading the request or the code is not a question. End with a line \
             exactly like this: `{prefix} {ready}` (no questions for the user) or `{prefix} {doubts}` (with questions); without that \
             line, the queue waits for the user."
        ),
        (PlanApproval::Never, Locale::PtBr) => format!(
            "{content} Não implemente: a fila aprova o plano sozinha, sem passar pelo usuário, e o Desenvolvedor começa em \
             seguida. Não faça perguntas ao usuário: diante de uma decisão em aberto, liste-a no fim do plano com a opção que você \
             recomenda e o motivo; o Desenvolvedor segue a recomendada."
        ),
        (PlanApproval::Never, Locale::En) => format!(
            "{content} Don't implement: the queue approves the plan by itself, without going through the user, and the Developer \
             starts right away. Don't ask the user questions: when facing an open decision, list it at the end of the plan with the \
             option you recommend and why; the Developer follows the recommended option."
        ),
    }
}

/// O que o agente sabe da parada para o usuário aprovar o resultado dele: com `Always`, que a fila para depois da resposta;
/// com `WhenInDoubt`, que ela só para com dúvidas, ditas na linha do resultado. Sem a parada, nada.
fn result_rule(approval: ResultApproval) -> String {
    let ResultMarker { prefix, ready, doubts } = result_marker();
    match (approval, locale()) {
        (ResultApproval::Never, _) => String::new(),
        (ResultApproval::Always, Locale::PtBr) => "\n\nA fila para depois da sua resposta: o usuário aprova o resultado ou pede \
             ajuste antes de o próximo agente começar. Se precisar de uma decisão dele, pergunte no fim e diga qual opção você \
             recomenda: a resposta chega como ajuste e você refaz; se ele aprovar sem responder, vale a recomendada. Não termine \
             dizendo que vai aguardar: o app mostra ao usuário os botões de aprovar e de ajustar."
            .to_string(),
        (ResultApproval::Always, Locale::En) => "\n\nThe queue stops after your reply: the user approves the result or asks for \
             adjustments before the next agent starts. If you need a decision from them, ask at the end and say which option you \
             recommend: the answer arrives as an adjustment and you redo it; if they approve without answering, the recommended \
             option holds. Don't end by saying you will wait: the app shows the user the approve and adjust buttons."
            .to_string(),
        (ResultApproval::WhenInDoubt, Locale::PtBr) => format!(
            "\n\nSem decisões para o usuário, o próximo agente começa em seguida. Se precisar de uma decisão que só o usuário \
             pode tomar, pergunte no fim e diga qual opção você recomenda: a fila para, a resposta chega como ajuste e você refaz; \
             se ele aprovar sem responder, vale a recomendada. O que você resolve lendo o pedido ou o código não é pergunta. \
             Escreva no fim uma linha exatamente assim: `{prefix} {ready}` (sem perguntas ao usuário) ou `{prefix} {doubts}` (com \
             perguntas); sem essa linha, a fila espera o usuário."
        ),
        (ResultApproval::WhenInDoubt, Locale::En) => format!(
            "\n\nWith no decisions for the user, the next agent starts right away. If you need a decision only the user can \
             make, ask at the end and say which option you recommend: the queue stops, the answer arrives as an adjustment and you \
             redo it; if they approve without answering, the recommended option holds. What you can settle by reading the request \
             or the code is not a question. Write at the end a line exactly like this: `{prefix} {ready}` (no questions for the \
             user) or `{prefix} {doubts}` (with questions); without that line, the queue waits for the user."
        ),
    }
}

/// Como o Desenvolvedor manda um bloqueio para trás em vez de entregar pela metade (o Testador reprovaria toda volta).
fn blocker_rule(context: &StageContext) -> String {
    let BlockerMarker { prefix, found, .. } = blocker_marker();
    let who_decides = match (context.blocker_resolver, locale()) {
        (Some(resolver), Locale::PtBr) => {
            format!("O {resolver} recebe o bloqueio e decide como seguir (pode perguntar ao usuário); depois a implementação volta para você.")
        }
        (Some(resolver), Locale::En) => {
            format!("The {resolver} agent receives the blocker and decides how to proceed (it may ask the user); then the implementation comes back to you.")
        }
        (None, Locale::PtBr) => "A execução para e o usuário decide como seguir.".to_string(),
        (None, Locale::En) => "The run stops and the user decides how to proceed.".to_string(),
    };
    match locale() {
        Locale::PtBr => format!(
            "\n\n## Bloqueios\nSe descobrir algo que impede concluir a tarefa direito (ex.: falta uma informação, o plano não previu algo \
             que muda a solução, uma dependência que não existe), não entregue pela metade nem invente a parte que falta: pare, explique o \
             bloqueio (o que falta, o que você já verificou e as opções que vê, com a que recomenda) e termine com uma linha exatamente \
             assim: `{prefix} {found}`. {who_decides} Uma dúvida que o plano ou a opção recomendada resolvem não é \
             bloqueio. Sem bloqueio, não use essa linha."
        ),
        Locale::En => format!(
            "\n\n## Blockers\nIf you discover something that prevents completing the task properly (e.g. missing information, the plan \
             didn't foresee something that changes the solution, a dependency that doesn't exist), don't deliver half the work or make up \
             the missing part: stop, explain the blocker (what is missing, what you have already checked and the options you see, with the \
             one you recommend) and end with a line exactly like this: `{prefix} {found}`. {who_decides} A doubt that the plan or the \
             recommended option settles is not a blocker. Without a blocker, don't use that line."
        ),
    }
}

/// Quem resolve: segue sozinho quando dá; senão pergunta ao usuário e a execução espera a resposta.
/// Resolução pedida pelo usuário, que escolheu o agente no "Para:" com o pedido parado num bloqueio: ele age no que a mensagem
/// pede (não só decide) e devolve ao Desenvolvedor.
fn chosen_blocker_resolution_task() -> String {
    let BlockerMarker { prefix, resolved, ask, .. } = blocker_marker();
    match locale() {
        Locale::PtBr => format!(
            "O Desenvolvedor parou num bloqueio da implementação (a última mensagem dele) e o usuário escolheu você para resolvê-lo, \
             com a mensagem dele. Faça o que ela pede, dentro do seu papel (por exemplo, commit, push e merge request de um \
             repositório de que o Desenvolvedor depende, para gerar a versão que ele precisa), e diga ao Desenvolvedor exatamente \
             como seguir, com o que você fez e o que resultou (links, versões). Se a solução precisa de um repositório que a tarefa \
             ainda não tem, declare o bloco ```{REPOSITORIES_BLOCK} com os repositórios da tarefa (os atuais, nas mesmas branches, \
             e o novo). Termine com uma linha exatamente assim: `{prefix} {resolved}`: o Desenvolvedor retoma a implementação. Se \
             não der para seguir sem uma decisão do usuário, faça perguntas objetivas, cada uma com a opção que você recomenda, e \
             termine com `{prefix} {ask}`: a execução para até ele responder, e a resposta chega para você."
        ),
        Locale::En => format!(
            "The Developer stopped at a blocker in the implementation (their last message) and the user chose you to resolve it, \
             with their message. Do what it asks, within your role (for example, the commit, push and merge request of a repository \
             the Developer depends on, to produce the version they need), and tell the Developer exactly how to proceed, with what \
             you did and its outcome (links, versions). If the solution needs a repository the task doesn't have yet, declare the \
             ```{REPOSITORIES_BLOCK} block with the task's repositories (the current ones, on the same branches, and the new one). \
             End with a line exactly like this: `{prefix} {resolved}`: the Developer resumes the implementation. If you can't go on \
             without a decision from the user, ask objective questions, each with the option you recommend, and end with \
             `{prefix} {ask}`: the run stops until they answer, and the answer comes to you."
        ),
    }
}

fn blocker_resolution_task() -> String {
    let BlockerMarker { prefix, resolved, ask, .. } = blocker_marker();
    match locale() {
        Locale::PtBr => format!(
            "O Desenvolvedor encontrou um bloqueio na implementação (a última mensagem dele) e mandou para você decidir. Se dá para \
             resolver com o pedido, o plano, o código e o que o usuário já respondeu, diga ao Desenvolvedor exatamente como seguir \
             (ajuste o plano no que for preciso) e termine com uma linha exatamente assim: `{prefix} {resolved}`. Se a solução \
             precisa de um repositório que a tarefa ainda não tem, declare antes dessa linha o bloco ```{REPOSITORIES_BLOCK} com os \
             repositórios da tarefa (os atuais, nas mesmas branches, e o novo): o Orquestra abre a cópia isolada do novo antes de o \
             Desenvolvedor retomar. Se só o usuário pode decidir, faça perguntas objetivas, cada uma com a opção que você \
             recomenda, e termine com `{prefix} {ask}`: a execução para até ele responder, e a resposta chega para você. Não \
             implemente: quem implementa é o Desenvolvedor."
        ),
        Locale::En => format!(
            "The Developer found a blocker in the implementation (their last message) and sent it to you to decide. If it can be \
             resolved with the request, the plan, the code and what the user has already answered, tell the Developer exactly how to \
             proceed (adjust the plan as needed) and end with a line exactly like this: `{prefix} {resolved}`. If the solution needs \
             a repository the task doesn't have yet, declare before that line the ```{REPOSITORIES_BLOCK} block with the task's \
             repositories (the current ones, on the same branches, and the new one): Orquestra opens the new one's isolated copy before \
             the Developer resumes. If only the user can decide, ask objective questions, each with the option you recommend, and \
             end with `{prefix} {ask}`: the run stops until they answer, and the answer comes to you. Don't implement: the Developer is the one who implements."
        ),
    }
}

/// Tarefa da etapa (sem o que é comum a todas).
fn step_task(context: &StageContext, in_copies: bool) -> String {
    let already_approved = plan_already_approved();
    match (context.step, locale()) {
        (StepKind::Plan, _) => plan_task(context.plan_approval),
        (StepKind::Implementation, Locale::PtBr) if context.developer_returns > 0 => {
            let delivery = if in_copies { "corrija os arquivos nas cópias e liste o que mudou" } else { "mostre o código corrigido completo e liste o que mudou" };
            format!(
                "A implementação voltou para você (volta {} de {}): corrija todos os apontamentos do Testador e do Revisor nas \
                 mensagens anteriores; {delivery}. {already_approved}",
                context.developer_returns, context.max_developer_returns
            )
        }
        (StepKind::Implementation, Locale::En) if context.developer_returns > 0 => {
            let delivery = if in_copies { "fix the files in the copies and list what changed" } else { "show the complete fixed code and list what changed" };
            format!(
                "The implementation came back to you (round {} of {}): address every point raised by the Tester and the Reviewer in \
                 the previous messages; {delivery}. {already_approved}",
                context.developer_returns, context.max_developer_returns
            )
        }
        (StepKind::Implementation, Locale::PtBr) if in_copies => format!(
            "Implemente o plano (ou o pedido, se não houver plano) alterando os arquivos nas cópias. {already_approved} Termine \
             com um resumo do que mudou, arquivo por arquivo, sem repetir o código inteiro: os outros agentes leem os arquivos."
        ),
        (StepKind::Implementation, Locale::En) if in_copies => format!(
            "Implement the plan (or the request, if there is no plan) by changing the files in the copies. {already_approved} End \
             with a summary of what changed, file by file, without repeating the whole code: the other agents read the files."
        ),
        (StepKind::Implementation, Locale::PtBr) => format!(
            "Implemente o plano (ou o pedido, se não houver plano). {already_approved} Mostre as mudanças completas em blocos \
             de código, arquivo por arquivo, e termine com um resumo do que foi feito."
        ),
        (StepKind::Implementation, Locale::En) => format!(
            "Implement the plan (or the request, if there is no plan). {already_approved} Show the complete changes in code blocks, \
             file by file, and end with a summary of what was done."
        ),
        (StepKind::Test, Locale::PtBr) if in_copies => "Verifique a implementação nas cópias contra o pedido e o plano: leia o que mudou (git status e \
            git diff), rode os testes e o build do projeto quando der (instale as dependências se faltarem) e liste os problemas \
            encontrados de forma objetiva."
            .to_string(),
        (StepKind::Test, Locale::En) if in_copies => "Verify the implementation in the copies against the request and the plan: read what \
            changed (git status and git diff), run the project's tests and build when possible (install the dependencies if they are \
            missing) and list the problems found objectively."
            .to_string(),
        (StepKind::Test, Locale::PtBr) => "Verifique a implementação mais recente contra o pedido e o plano: casos de teste (inclusive limites e \
            erros), o que passaria e o que falharia. Liste os problemas encontrados de forma objetiva."
            .to_string(),
        (StepKind::Test, Locale::En) => "Verify the implementation, in its latest version, against the request and the plan: test cases \
            (including edge cases and errors), what would pass and what would fail. List the problems found objectively."
            .to_string(),
        (StepKind::Contribution, _) => {
            tr("Contribua com o seu papel sobre o que foi feito até aqui.", "Contribute from your role to what has been done so far.").to_string()
        }
        (StepKind::JudgeReview, Locale::PtBr) => format!(
            "Você é um dos {} juízes do painel de revisão. Sem ver os outros juízes, avalie se a implementação mais recente \
             atende ao pedido com qualidade: correção, clareza, riscos e aderência ao plano.{}",
            context.judge_count,
            if in_copies { " Leia o que mudou nas cópias (git diff); não altere nada." } else { "" }
        ),
        (StepKind::JudgeReview, Locale::En) => format!(
            "You are one of the {} judges of the review panel. Without seeing the other judges, assess whether the latest \
             implementation fulfills the request with quality: correctness, clarity, risks and adherence to the plan.{}",
            context.judge_count,
            if in_copies { " Read what changed in the copies (git diff); don't change anything." } else { "" }
        ),
        (StepKind::JudgeDebate, _) => tr(
            "Leia as avaliações dos outros juízes e dê o seu voto final: mantenha ou mude de posição, \
             justificando em poucas linhas.",
            "Read the other judges' reviews and give your final vote: keep or change your position, justifying it in a few lines.",
        )
        .to_string(),
        (StepKind::Delivery, _) if context.is_after_publication => {
            published_follow_up_task(context.integrations.contains(&IntegrationKind::Youtrack))
        }
        (StepKind::Delivery, _) => delivery_task(context),
        (StepKind::BlockerResolution, _) if context.resolver_chosen_by_user => chosen_blocker_resolution_task(),
        (StepKind::BlockerResolution, _) => blocker_resolution_task(),
        (StepKind::Verdict, _) => String::new(),
    }
}

/// Pedido da linha de veredito, nas etapas que decidem.
fn verdict_rule(in_copies: bool) -> String {
    let VerdictMarker { prefix, approved, rejected } = verdict_marker();
    match locale() {
        Locale::PtBr => {
            // Sem repositório ninguém executa nada: isso não pode virar motivo de reprovação.
            let not_a_reason = if in_copies { "" } else { ", nunca pela falta de execução, de arquivos gravados ou de evidência de que os testes rodaram" };
            format!(
                "\n\nTermine a resposta com uma linha exatamente assim: `{prefix} {approved}` ou \
                 `{prefix} {rejected}`. Reprove só com apontamentos concretos do que precisa mudar no que foi entregue\
                 {not_a_reason}; sem essa linha a resposta conta como reprovação."
            )
        }
        Locale::En => {
            let not_a_reason = if in_copies { "" } else { ", never for the lack of execution, of saved files or of evidence that the tests ran" };
            format!(
                "\n\nEnd the reply with a line exactly like this: `{prefix} {approved}` or `{prefix} {rejected}`. Reject only with \
                 concrete points about what needs to change in what was delivered{not_a_reason}; without that line the reply counts as \
                 a rejection."
            )
        }
    }
}

/// Instrução da etapa, somada ao papel do agente no prompt de sistema.
pub fn stage_brief(context: &StageContext) -> String {
    let sequence = context.sequence.join(" → ");
    let in_copies = !open_copies(context).is_empty();
    let heading = orchestration_heading();
    let common = match locale() {
        Locale::PtBr => format!(
            "{heading}\nVocê atua na fila \"{}\": {sequence}. Você é a etapa {} de {}. O pedido do usuário chega como mensagem \
             dele; as respostas dos outros agentes chegam marcadas com [Agente · etapa]. {}",
            context.queue_name,
            context.position + 1,
            context.sequence.len(),
            workspace_note(context),
        ),
        Locale::En => format!(
            "{heading}\nYou act in the queue \"{}\": {sequence}. You are step {} of {}. The user's request arrives as their \
             message; the other agents' replies arrive marked with [Agent · step]. {}",
            context.queue_name,
            context.position + 1,
            context.sequence.len(),
            workspace_note(context),
        ),
    };
    let task = step_task(context, in_copies);
    let blocker = if context.step == StepKind::Implementation { blocker_rule(context) } else { String::new() };
    let verdict = if context.step.expects_verdict() { verdict_rule(in_copies) } else { String::new() };
    // Depois do plano ninguém responde perguntas até a execução terminar (só quem resolve um bloqueio e quem tem o resultado
    // aprovado pelo usuário perguntam): vale sobre a instrução geral de perguntar.
    let result = result_rule(context.result_approval);
    let no_questions = if matches!(context.step, StepKind::Plan | StepKind::BlockerResolution) || context.result_approval != ResultApproval::Never {
        ""
    } else {
        tr(
            "\n\nO usuário não responde durante a execução: não faça perguntas a ele (nem com o bloco question). Diante de uma \
             dúvida, siga o plano aprovado e a opção recomendada nele, registre a suposição e continue.",
            "\n\nThe user doesn't answer during the run: don't ask them questions (not even with the question block). When in \
             doubt, follow the approved plan and the option it recommends, record the assumption and carry on.",
        )
    };
    let browser = if context.uses_browser { format!("\n\n{}", browser_testing()) } else { String::new() };
    let limits = limits_rule(context.limits);
    format!("{common}\n\n{task}{browser}{blocker}{no_questions}{result}{limits}{verdict}")
}

/// Quem está respondendo: as respostas dele voltam como turnos do assistente; as dos outros, como texto marcado.
pub struct Speaker<'a> {
    pub agent_id: &'a str,
    pub provider_id: &'a str,
    pub model: &'a str,
}

impl Speaker<'_> {
    fn wrote(&self, message: &Message) -> bool {
        message.agent_id.as_deref() == Some(self.agent_id)
            && message.provider_id.as_deref() == Some(self.provider_id)
            && message.model.as_deref() == Some(self.model)
    }
}

/// Conversa vista pelo agente: pedidos do usuário (com anexos), as próprias respostas e as dos outros agentes marcadas
/// com `label` (ex.: "[Testador · testes]"). Respostas com erro ou ainda em andamento ficam de fora, e as interrompidas
/// levam um aviso. Turnos seguidos do mesmo lado viram um só, e o pedido termina com o usuário.
pub fn orchestration_history(
    messages: &[Message],
    speaker: &Speaker,
    label: &dyn Fn(&Message) -> String,
    contents: &BTreeMap<String, Binary>,
    provider: &dyn LlmProvider,
) -> Vec<PromptMessage> {
    let mut history: Vec<PromptMessage> = Vec::new();
    let usable = messages
        .iter()
        .filter(|m| !matches!(m.status, MessageStatus::Error | MessageStatus::Streaming))
        .filter(|m| !m.content.trim().is_empty() || !m.attachments.is_empty());
    for message in usable {
        let reply = if message.status == MessageStatus::Cancelled {
            format!("{}\n\n{}", message.content, interrupted_reply())
        } else {
            message.content.clone()
        };
        let (role, content) = match message.role {
            Role::User => {
                let mut blocks: Vec<ContentBlock> =
                    message.attachments.iter().map(|a| attachment_block(a, contents.get(&a.id), provider)).collect();
                if !message.content.trim().is_empty() {
                    blocks.push(ContentBlock::Text(message.content.clone()));
                }
                (Role::User, blocks)
            }
            Role::Assistant if speaker.wrote(message) => (Role::Assistant, vec![ContentBlock::Text(reply)]),
            Role::Assistant => (Role::User, vec![ContentBlock::Text(format!("[{}]\n{reply}", label(message)))]),
        };
        match history.last_mut() {
            Some(last) if last.role == role => last.content.extend(content),
            _ => history.push(PromptMessage { role, content }),
        }
    }
    if history.last().is_none_or(|last| last.role == Role::Assistant) {
        history.push(PromptMessage::text(Role::User, your_turn()));
    }
    history
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::agent::ModelRef;
    use crate::domain::effort::Effort;
    use crate::domain::locale::with_locale;
    use crate::domain::orchestration::{BLOCKER_ASK_WORD, BLOCKER_PREFIX, BLOCKER_RESOLVED_WORD, PLAN_PREFIX, VERDICT_PREFIX};

    struct TextOnly;

    #[async_trait::async_trait]
    impl LlmProvider for TextOnly {
        fn id(&self) -> &str {
            "texto"
        }
        fn info(&self) -> crate::domain::provider::ProviderInfo {
            unimplemented!()
        }
        async fn stream_chat(
            &self,
            _: crate::application::ports::ChatRequest,
            _: &dyn crate::application::ports::TokenSink,
            _: &crate::application::ports::CancelSignal,
        ) -> Result<crate::application::ports::ChatOutcome, String> {
            unimplemented!()
        }
    }

    fn reply(agent: &str, model: &str, step: StepKind, text: &str) -> Message {
        let mut message = Message::agent_placeholder(agent, "run", step, &ModelRef { provider_id: "demo".into(), model: model.into(), effort: Effort::default() });
        message.content = text.into();
        message.status = MessageStatus::Complete;
        message
    }

    fn texts(history: &[PromptMessage]) -> Vec<(Role, String)> {
        history
            .iter()
            .map(|m| {
                let text = m.content.iter().map(|b| if let ContentBlock::Text(t) = b { t.as_str() } else { "" }).collect::<Vec<_>>().join("|");
                (m.role, text)
            })
            .collect()
    }

    #[test]
    fn own_replies_are_assistant_turns_and_the_others_are_labeled_context() {
        let messages = [
            Message::user("crie a função".into()),
            reply("planner", "m1", StepKind::Plan, "1. fazer"),
            reply("developer", "m2", StepKind::Implementation, "fn f() {}"),
            reply("tester", "m3", StepKind::Test, "falta teste\nVEREDITO: REPROVADO"),
        ];
        let label = |m: &Message| format!("{} · {}", m.agent_id.clone().unwrap(), m.step.unwrap().label());
        let developer = Speaker { agent_id: "developer", provider_id: "demo", model: "m2" };
        let history = orchestration_history(&messages, &developer, &label, &BTreeMap::new(), &TextOnly);
        assert_eq!(
            texts(&history),
            vec![
                (Role::User, "crie a função|[planner · plano]\n1. fazer".to_string()),
                (Role::Assistant, "fn f() {}".to_string()),
                (Role::User, "[tester · testes]\nfalta teste\nVEREDITO: REPROVADO".to_string()),
            ]
        );
    }

    #[test]
    fn ends_with_the_user_even_when_the_speaker_spoke_last() {
        let messages = [
            Message::user("revise".into()),
            reply("reviewer", "outro", StepKind::JudgeReview, "ok\nVEREDITO: APROVADO"),
            reply("reviewer", "eu", StepKind::JudgeReview, "ruim\nVEREDITO: REPROVADO"),
        ];
        let judge = Speaker { agent_id: "reviewer", provider_id: "demo", model: "eu" };
        let history = orchestration_history(&messages, &judge, &|_| "juiz".into(), &BTreeMap::new(), &TextOnly);
        let roles: Vec<Role> = history.iter().map(|m| m.role).collect();
        assert_eq!(roles, vec![Role::User, Role::Assistant, Role::User]);
        assert_eq!(texts(&history).last().unwrap().1, YOUR_TURN);
        let in_english = with_locale(Locale::En, || orchestration_history(&messages, &judge, &|_| "judge".into(), &BTreeMap::new(), &TextOnly));
        assert_eq!(texts(&in_english).last().unwrap().1, YOUR_TURN_EN);
    }

    #[test]
    fn interrupted_replies_are_flagged_and_replies_in_progress_are_left_out() {
        let mut cut = reply("developer", "m2", StepKind::Implementation, "fn f() {");
        cut.status = MessageStatus::Cancelled;
        let mut going = reply("reviewer", "m3", StepKind::JudgeReview, "metade da avaliação");
        going.status = MessageStatus::Streaming;
        let messages = [Message::user("crie a função".into()), cut, going];
        let tester = Speaker { agent_id: "tester", provider_id: "demo", model: "m9" };
        let history = orchestration_history(&messages, &tester, &|_| "dev".into(), &BTreeMap::new(), &TextOnly);
        assert_eq!(texts(&history), vec![(Role::User, format!("crie a função|[dev]
fn f() {{

{INTERRUPTED_REPLY_PT_BR}"))]);
    }

    fn context<'a>(sequence: &'a [String], position: usize, step: StepKind) -> StageContext<'a> {
        StageContext {
            queue_name: "Padrão",
            sequence,
            position,
            step,
            developer_returns: 0,
            max_developer_returns: 2,
            blocker_resolver: None,
            judge_count: 1,
            repositories: &[],
            local_projects: &[],
            is_after_publication: false,
            uses_browser: false,
            plan_approval: PlanApproval::Always,
            result_approval: ResultApproval::Never,
            resolver_chosen_by_user: false,
            integrations: &[IntegrationKind::Gitlab, IntegrationKind::Github, IntegrationKind::Youtrack],
            limits: RequestLimits::default(),
        }
    }

    #[test]
    fn the_brief_warns_about_the_request_limits_only_when_there_are_some() {
        let sequence = ["Planejador".to_string(), "Testador".to_string()];
        let brief = |limits| stage_brief(&StageContext { limits, ..context(&sequence, 1, StepKind::Test) });
        assert!(!brief(RequestLimits::default()).contains("Este pedido é só"));
        assert!(brief(RequestLimits { is_scoped: true, is_read_only: false }).contains("não faça commit, push nem MR"));
        let read_only = brief(RequestLimits { is_scoped: true, is_read_only: true });
        assert!(read_only.contains("só de consulta") && !read_only.contains("só para parte da fila"));
    }

    #[test]
    fn brief_asks_for_the_verdict_only_where_it_decides() {
        let sequence = ["Planejador".to_string(), "Desenvolvedor".to_string(), "Testador".to_string()];
        let brief = |step, developer_returns| {
            stage_brief(&StageContext { developer_returns, blocker_resolver: Some("Planejador"), judge_count: 3, ..context(&sequence, 1, step) })
        };
        assert!(brief(StepKind::Test, 0).contains("VEREDITO: APROVADO"));
        assert!(!brief(StepKind::Plan, 0).contains(VERDICT_PREFIX));
        assert!(brief(StepKind::Implementation, 2).contains("volta 2 de 2"));
        // Aprovar o plano não deixa mensagem: o Desenvolvedor precisa saber pelo brief, na primeira vez e nas voltas.
        assert!(
            brief(StepKind::Implementation, 0).contains(PLAN_ALREADY_APPROVED_PT_BR)
                && brief(StepKind::Implementation, 1).contains(PLAN_ALREADY_APPROVED_PT_BR)
        );
        assert!(brief(StepKind::Plan, 0).contains("Não termine dizendo que vai aguardar"));
        // Sem ferramentas de execução, não executar não é motivo de reprovação.
        assert!(brief(StepKind::Test, 0).contains(NO_REPOSITORY_PT_BR) && brief(StepKind::Test, 0).contains("nunca pela falta de execução"));
        assert!(brief(StepKind::Plan, 0).contains("Planejador → Desenvolvedor → Testador") && brief(StepKind::Plan, 0).contains("etapa 2 de 3"));
        // Só o Planejador pergunta: depois da aprovação ninguém responde até a execução terminar.
        assert!(!brief(StepKind::Plan, 0).contains("não faça perguntas"));
        assert!(brief(StepKind::Implementation, 0).contains("não faça perguntas") && brief(StepKind::JudgeDebate, 0).contains("não faça perguntas"));
    }

    #[test]
    fn the_plan_ends_as_the_queue_approval_needs() {
        let sequence = ["Planejador".to_string(), "Desenvolvedor".to_string()];
        let plan = |plan_approval| stage_brief(&StageContext { plan_approval, ..context(&sequence, 0, StepKind::Plan) });
        let always = plan(PlanApproval::Always);
        assert!(always.contains("O usuário aprova o plano") && !always.contains(PLAN_PREFIX));
        let in_doubt = plan(PlanApproval::WhenInDoubt);
        assert!(in_doubt.contains("`PLANO: PRONTO`") && in_doubt.contains("`PLANO: DÚVIDAS`"));
        assert!(in_doubt.contains("a fila espera o usuário"), "sem a linha, conta como dúvida");
        let never = plan(PlanApproval::Never);
        assert!(never.contains("Não faça perguntas ao usuário") && never.contains("segue a recomendada") && !never.contains(PLAN_PREFIX));
        assert!([always, in_doubt, never].iter().all(|brief| brief.contains(PLAN_CONTENT_PT_BR)));
    }

    #[test]
    fn developer_learns_to_send_blockers_back_and_the_resolver_how_to_decide() {
        let sequence = ["Planejador".to_string(), "Desenvolvedor".to_string()];
        let brief = |step, blocker_resolver| stage_brief(&StageContext { blocker_resolver, ..context(&sequence, 1, step) });
        let implementation = brief(StepKind::Implementation, Some("Planejador"));
        assert!(implementation.contains("`BLOQUEIO: ENCONTRADO`") && implementation.contains("O Planejador recebe o bloqueio"));
        assert!(brief(StepKind::Implementation, None).contains("A execução para e o usuário decide"));
        assert!(!brief(StepKind::Test, Some("Planejador")).contains(BLOCKER_PREFIX));
        let resolution = brief(StepKind::BlockerResolution, Some("Planejador"));
        assert!(resolution.contains(BLOCKER_RESOLVED_WORD) && resolution.contains(BLOCKER_ASK_WORD));
        assert!(!resolution.contains("não faça perguntas"), "quem resolve pode perguntar ao usuário");
    }

    #[test]
    fn in_english_the_brief_asks_for_the_english_markers() {
        with_locale(Locale::En, || {
            let sequence = ["Planner".to_string(), "Developer".to_string(), "Tester".to_string()];
            let brief = |step| stage_brief(&StageContext { blocker_resolver: Some("Planner"), ..context(&sequence, 1, step) });
            let test = brief(StepKind::Test);
            assert!(test.starts_with("# Orchestration\nYou act in the queue \"Padrão\": Planner → Developer → Tester. You are step 2 of 3."));
            assert!(test.contains("`VERDICT: APPROVED` or `VERDICT: REJECTED`") && test.contains(NO_REPOSITORY_EN));
            assert!(test.contains("never for the lack of execution") && test.contains("don't ask them questions"));
            let implementation = brief(StepKind::Implementation);
            assert!(implementation.contains("## Blockers") && implementation.contains("`BLOCKER: FOUND`"));
            assert!(implementation.contains("The Planner agent receives the blocker") && implementation.contains(PLAN_ALREADY_APPROVED_EN));
            let resolution = brief(StepKind::BlockerResolution);
            assert!(resolution.contains("`BLOCKER: RESOLVED`") && resolution.contains("`BLOCKER: ASK`"));
            let in_doubt = stage_brief(&StageContext { plan_approval: PlanApproval::WhenInDoubt, ..context(&sequence, 0, StepKind::Plan) });
            assert!(in_doubt.contains("`PLAN: READY`") && in_doubt.contains("`PLAN: QUESTIONS`") && in_doubt.contains(PLAN_CONTENT_EN));
            // Nada do português escapa para o inglês.
            for text in [&test, &implementation, &resolution, &in_doubt] {
                assert!(!text.contains("VEREDITO") && !text.contains("BLOQUEIO") && !text.contains("PLANO:") && !text.contains("Você"), "{text}");
            }
        });
    }

    #[test]
    fn the_result_approval_tells_the_agent_whether_the_queue_stops_and_how_to_say_it_has_doubts() {
        let sequence = ["Desenvolvedor".to_string(), "Testador".to_string()];
        let brief = |approval| stage_brief(&StageContext { result_approval: approval, ..context(&sequence, 0, StepKind::Implementation) });
        let never = brief(ResultApproval::Never);
        assert!(never.contains("não faça perguntas a ele") && !never.contains("RESULTADO:"), "sem parada, como antes");
        let always = brief(ResultApproval::Always);
        assert!(always.contains("A fila para depois da sua resposta") && !always.contains("não faça perguntas a ele"));
        let in_doubt = brief(ResultApproval::WhenInDoubt);
        assert!(in_doubt.contains("`RESULTADO: PRONTO`") && in_doubt.contains("`RESULTADO: DÚVIDAS`"));
        with_locale(Locale::En, || {
            let in_doubt = stage_brief(&StageContext { result_approval: ResultApproval::WhenInDoubt, ..context(&sequence, 0, StepKind::Implementation) });
            assert!(in_doubt.contains("`RESULT: READY`") && in_doubt.contains("`RESULT: QUESTIONS`") && !in_doubt.contains("RESULTADO"));
        });
    }

    #[test]
    fn brief_points_to_the_work_copies_and_the_planner_to_the_repositories_block() {
        let sequence = ["Planejador".to_string(), "Desenvolvedor".to_string(), "Testador".to_string()];
        let repository = RunRepository {
            project: "cloud/caixa".into(),
            code_host: crate::domain::setup::IntegrationKind::Gitlab,
            branch: "feature/CLOUD-1".into(),
            base_branch: None,
            local_path: Some("C:/repos/caixa".into()),
            needs_clone: false,
            work_copy: Some("C:/repos/.orquestra/caixa-1".into()),
            copy_state: WorkCopyState::Open,
        };
        let local = LocalRepository {
            name: "caixa".into(),
            path: "C:/repos/caixa".into(),
            remote_url: None,
            project: Some("cloud/caixa".into()),
            code_host: Some(crate::domain::setup::IntegrationKind::Gitlab),
        };
        let repositories = [repository];
        let brief_at = |step, position, is_after_publication| {
            stage_brief(&StageContext {
                repositories: &repositories,
                local_projects: std::slice::from_ref(&local),
                is_after_publication,
                ..context(&sequence, position, step)
            })
        };
        let brief = |step, position| brief_at(step, position, false);
        let test = brief(StepKind::Test, 2);
        assert!(test.contains("- cloud/caixa: C:/repos/.orquestra/caixa-1 (branch feature/CLOUD-1)") && test.contains(IN_WORK_COPIES_PT_BR));
        assert!(!test.contains("nunca pela falta de execução"), "na cópia, os testes rodam de verdade");
        assert!(brief(StepKind::Implementation, 1).contains("alterando os arquivos nas cópias"));
        let plan = brief(StepKind::Plan, 0);
        assert!(plan.contains("```repositories") && plan.contains("- cloud/caixa (gitlab): C:/repos/caixa"));
        assert!(plan.contains("- cloud/caixa (branch feature/CLOUD-1)"), "o Planejador vê os repositórios atuais");

        // O Publicador publica; chamado depois da publicação, atende ao pedido (as threads do MR) sem abrir outro MR.
        assert!(brief(StepKind::Delivery, 2).contains("create_merge_request"));
        let follow_up = brief_at(StepKind::Delivery, 2, true);
        assert!(follow_up.contains("reply_to_merge_request_discussion") && follow_up.contains("resolve_merge_request_discussion"));
        assert!(follow_up.contains(DELIVERING_FROM_COPIES_PT_BR) && !follow_up.contains(AFTER_PUBLICATION_PT_BR), "ele ainda faz commit e push");
        assert!(brief_at(StepKind::Test, 2, true).contains(AFTER_PUBLICATION_PT_BR), "quem vem depois dele só lê");

        // Com o YouTrack, ele comenta na tarefa; só com o GitLab conectado, o roteiro nem fala do YouTrack nem do GitHub.
        assert!(brief(StepKind::Delivery, 2).contains("add_issue_comment") && follow_up.contains("YouTrack"));
        let without_youtrack = |is_after_publication| {
            stage_brief(&StageContext {
                repositories: &repositories,
                is_after_publication,
                integrations: &[IntegrationKind::Gitlab],
                ..context(&sequence, 2, StepKind::Delivery)
            })
        };
        for brief in [without_youtrack(false), without_youtrack(true)] {
            assert!(!brief.contains("YouTrack") && !brief.contains("add_issue_comment"), "{brief}");
            assert!(!brief.contains("GitHub") && !brief.contains("github_") && brief.contains("gitlab_"), "{brief}");
        }
        let gitlab_only_plan =
            stage_brief(&StageContext { integrations: &[IntegrationKind::Gitlab], ..context(&sequence, 0, StepKind::Plan) });
        assert!(gitlab_only_plan.contains("- host: gitlab, onde o projeto fica") && gitlab_only_plan.contains("projeto no GitLab;"));
        assert!(!gitlab_only_plan.contains("GitHub") && !gitlab_only_plan.contains("github"), "{gitlab_only_plan}");
        let delivery = without_youtrack(false);
        assert!(delivery.contains("create_merge_request") && delivery.contains("Termine com o link de cada MR.\n"));

        // Em inglês, as mesmas regras e o mesmo bloco de repositórios.
        with_locale(Locale::En, || {
            assert!(brief(StepKind::Test, 2).contains(IN_WORK_COPIES_EN));
            let plan = brief(StepKind::Plan, 0);
            assert!(plan.contains("## Task repositories") && plan.contains("```repositories") && plan.contains("- cloud/caixa (gitlab): C:/repos/caixa"));
            let delivery = brief(StepKind::Delivery, 2);
            assert!(delivery.contains("create_merge_request") && delivery.contains("- cloud/caixa (GitLab): from branch feature/CLOUD-1 to the project's default branch"));
            assert!(brief_at(StepKind::Test, 2, true).contains(AFTER_PUBLICATION_EN));
        });
    }
}
