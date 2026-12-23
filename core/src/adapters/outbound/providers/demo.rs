use std::time::Duration;

use async_trait::async_trait;

use crate::application::ports::{
    ActivityKind, CancelSignal, ChatActivity, ChatOutcome, ChatRequest, ContentBlock, LlmProvider, StopReason, TokenSink, TokenUsage,
};
use crate::application::intent_router::{ROUTER_HEADING, ROUTER_HEADING_EN};
use crate::application::recovery_advisor::{RECOVERY_HEADING, RECOVERY_HEADING_EN};
use crate::application::orchestration_prompt::{ORCHESTRATION_HEADING, ORCHESTRATION_HEADING_EN, YOUR_TURN, YOUR_TURN_EN};
use crate::domain::attachment::AttachmentKind;
use crate::domain::locale::{locale, tr, Locale};
use crate::domain::orchestration::{
    blocker_marker, result_marker, verdict_marker, BlockerMarker, ResultMarker, VerdictMarker, BLOCKER_MARKERS, RESULT_MARKERS,
    VERDICT_MARKERS,
};
use crate::domain::conversation::Role;
use crate::domain::effort::Effort;
use crate::domain::provider::{ModelInfo, ProviderInfo, ProviderStatus};
use crate::domain::repository::REPOSITORIES_BLOCK;

const CHUNK_DELAY: Duration = Duration::from_millis(16);
/// Pausa de "pensando" antes do primeiro trecho, para a linha de status mostrar as duas fases.
const THINKING_DELAY: Duration = Duration::from_millis(300);
/// Janela fictícia, pequena o bastante para o anel de contexto andar numa conversa de teste.
const DEMO_CONTEXT_WINDOW: u64 = 32_000;
/// O eco aceita qualquer nível: estes são os das CLIs atuais, para mostrar o seletor completo.
const DEMO_EFFORT_LEVELS: [&str; 6] = ["low", "medium", "high", "xhigh", "max", "ultra"];
/// Estimativa grosseira de tokens: cerca de 4 caracteres cada.
const CHARS_PER_TOKEN: u64 = 4;

/// Provedor local de demonstração: responde em streaming sem rede, para validar UI e protocolo.
pub struct DemoProvider;

#[async_trait]
impl LlmProvider for DemoProvider {
    fn id(&self) -> &str {
        "demo"
    }

    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            id: "demo".into(),
            name: tr("Demonstração", "Demo").into(),
            vendor: "Orquestra".into(),
            status: ProviderStatus::Ready,
            status_detail: None,
            account: None,
            requires_account: false,
            models: vec![ModelInfo::new("demo-echo", tr("Eco (local)", "Echo (local)"))
                .with_limits(Some(DEMO_CONTEXT_WINDOW), Effort::list(&DEMO_EFFORT_LEVELS))],
        }
    }

    /// O Eco também faz a escolha automática nos testes (responde no formato quando reconhece o pedido).
    fn utility_models(&self) -> Vec<String> {
        vec!["demo-echo".into()]
    }

    /// Lê tudo: serve para testar anexos sem rede.
    fn accepts_attachment(&self, _: AttachmentKind) -> bool {
        true
    }

    async fn stream_chat(
        &self,
        request: ChatRequest,
        sink: &dyn TokenSink,
        cancel: &CancelSignal,
    ) -> Result<ChatOutcome, String> {
        if fails_as_demo(&request) {
            return Err(tr(
                "Modo demonstração: o LLM do Testador falhou (simulado pelo pedido).",
                "Demo mode: the Tester's LLM failed (simulated by the request).",
            )
            .into());
        }
        let reply = compose_reply(&request);
        sink.activity(ChatActivity::new(ActivityKind::Thinking));
        tokio::select! {
            _ = tokio::time::sleep(THINKING_DELAY) => {}
            _ = cancel.cancelled() => return Ok(ChatOutcome::cancelled(Vec::new())),
        }
        sink.activity(ChatActivity::new(ActivityKind::Writing));
        let mut sent = String::new();
        for chunk in reply.split_inclusive([' ', '\n']) {
            if cancel.is_cancelled() {
                return Ok(ChatOutcome::cancelled(vec![ContentBlock::Text(sent)]));
            }
            sink.push(chunk);
            sent.push_str(chunk);
            sink.output_tokens(sent.chars().count() as u64 / CHARS_PER_TOKEN);
            tokio::time::sleep(CHUNK_DELAY).await;
        }
        let usage = TokenUsage { input_tokens: estimated_tokens(&request), output_tokens: sent.chars().count() as u64 / CHARS_PER_TOKEN };
        Ok(ChatOutcome { stop_reason: StopReason::EndTurn, content: vec![ContentBlock::Text(sent)], usage })
    }
}

/// Tokens do pedido pelo tamanho do texto (sem rede não há contagem real).
fn estimated_tokens(request: &ChatRequest) -> u64 {
    let text_chars: usize = request
        .messages
        .iter()
        .flat_map(|m| &m.content)
        .map(|b| match b {
            ContentBlock::Text(text) => text.chars().count(),
            _ => 0,
        })
        .sum();
    let system_chars = request.system_prompt.as_deref().map_or(0, |p| p.chars().count());
    (text_chars + system_chars) as u64 / CHARS_PER_TOKEN
}

/// Pedido que mostra, sem rede, todos os formatos que o chat desenha (em português e em inglês).
const SHOWCASE_TRIGGERS: [&str; 2] = ["formatos", "formats"];

/// Pedido que, numa fila, faz o Testador e os juízes da demonstração reprovarem sempre (para ver as voltas ao Desenvolvedor).
pub const DEMO_REJECT_TRIGGER: &str = "reprove sempre";
const DEMO_REJECT_TRIGGER_EN: &str = "always reject";
/// Pedido que, numa fila, faz o Desenvolvedor da demonstração avisar um bloqueio e quem resolve perguntar ao usuário; a
/// resposta do usuário (sem o gatilho) resolve e a fila segue.
pub const DEMO_BLOCKER_TRIGGER: &str = "simule um bloqueio";
const DEMO_BLOCKER_TRIGGER_EN: &str = "simulate a blocker";
/// Pedido que, numa fila que pede a linha do resultado, faz o agente da demonstração terminar com uma pergunta ao usuário
/// (o resultado com dúvidas); a resposta do usuário (sem o gatilho) deixa o resultado pronto.
pub const DEMO_DOUBT_TRIGGER: &str = "simule uma dúvida";
const DEMO_DOUBT_TRIGGER_EN: &str = "simulate a doubt";
/// Pedido que, numa fila, faz o Testador da demonstração falhar como um LLM fora do ar (para ver o "Continuar" e a escolha
/// do agente que recebe a próxima mensagem); uma mensagem sem o gatilho segue normal.
pub const DEMO_FAILURE_TRIGGER: &str = "simule uma falha";
const DEMO_FAILURE_TRIGGER_EN: &str = "simulate a failure";
/// Começo da tarefa do Testador (`stage_brief`), em cada idioma: é por ele que a demonstração sabe que a vez é do Testador.
const DEMO_TEST_TASKS: [&str; 2] = ["Verifique a implementação", "Verify the implementation"];
/// Começo da lista de projetos com pasta local que o Planejador recebe, em cada idioma.
const LOCAL_PROJECTS_HEADINGS: [&str; 2] = ["Projetos com pasta local", "Projects with a local folder"];
/// Palavra que faz o Planejador da demonstração escolher um repositório, em cada idioma.
const REPOSITORY_WORDS: [&str; 2] = ["repositório", "repository"];

/// O texto (já em minúsculas) cita um dos gatilhos.
fn mentions(lowercase_text: &str, triggers: &[&str]) -> bool {
    triggers.iter().any(|trigger| lowercase_text.contains(trigger))
}

/// O prompt de sistema é de uma etapa de fila (o título da orquestração em qualquer idioma).
fn is_orchestration(system: &str) -> bool {
    [ORCHESTRATION_HEADING, ORCHESTRATION_HEADING_EN].iter().any(|heading| system.contains(heading))
}

fn compose_reply(request: &ChatRequest) -> String {
    let notice = crate::application::chat_service::no_repository_notice();
    if request.system_prompt.as_deref().is_some_and(|prompt| prompt.contains(notice)) {
        return notice.into();
    }
    if request.system_prompt.as_deref().is_some_and(|p| p.starts_with(ROUTER_HEADING) || p.starts_with(ROUTER_HEADING_EN)) {
        return route_reply(last_user_text(request));
    }
    if request.system_prompt.as_deref().is_some_and(|p| p.starts_with(RECOVERY_HEADING) || p.starts_with(RECOVERY_HEADING_EN)) {
        return recovery_reply(last_user_text(request));
    }
    if let Some(system) = request.system_prompt.as_deref().filter(|p| is_orchestration(p)) {
        return orchestration_reply(request, system);
    }
    let last_user = last_user_text(request);
    if mentions(&last_user.to_lowercase(), &SHOWCASE_TRIGGERS) {
        return tr(FORMAT_SHOWCASE_PT_BR, FORMAT_SHOWCASE_EN).to_string();
    }
    echo_reply(request, last_user)
}

/// A escolha automática do Eco, previsível pelas palavras do pedido (o último bloco do texto): falha simulada, pergunta,
/// só análise com o Planejador, só os testes com o Testador, continuar a execução parada ou a fila inteira. Com um agente
/// chamado com @, ele atende: dele em diante com "siga a fila", senão o padrão que o prompt traz.
fn route_reply(prompt: &str) -> String {
    let request = prompt.rsplit("\n\n").next().unwrap_or(prompt).to_lowercase();
    let has_agent = |id: &str| prompt.contains(&format!("- agentId \"{id}\""));
    let has = |words: &[&str]| words.iter().any(|word| request.contains(word));
    if has(&["falhe a escolha", "fail the choice"]) {
        return tr("Não sei dizer.", "I can't tell.").into();
    }
    if let Some(section) = prompt.split("\n\n").find(|section| section.contains("com @: agentId") || section.contains("with @: agentId")) {
        let agent = section.split('"').nth(1).unwrap_or_default();
        if has(&["siga a fila", "follow the queue"]) {
            return format!(r#"{{"kind":"fromAgent","agentId":"{agent}","reason":"Eco: o texto pede para seguir a fila."}}"#);
        }
        return section.find('{').zip(section.rfind('}')).map(|(start, end)| section[start..=end].to_string()).unwrap_or_default();
    }
    if has(&["quem deve revisar", "who should review"]) && has_agent("reviewer") && has_agent("tester") {
        return r#"{"kind":"clarify","question":"Quem deve revisar?","options":[{"label":"O Revisor","kind":"onlyAgent","agentId":"reviewer","readOnly":true},{"label":"O Testador","kind":"onlyAgent","agentId":"tester"}]}"#.into();
    }
    if has(&["o que foi implementado?", "what was implemented?"]) && has_agent("developer") {
        return r#"{"kind":"onlyAgent","agentId":"developer","readOnly":true,"reason":"Eco: pergunta sobre a implementação anterior."}"#.into();
    }
    if has(&["resuma a fila inteira", "summarize the whole queue"]) {
        return r#"{"kind":"wholeQueue","readOnly":true,"reason":"Eco: consulta sobre a fila."}"#.into();
    }
    if has(&["analise", "analyze", "explique", "explain", "sem implementar"]) && has_agent("planner") {
        return r#"{"kind":"onlyAgent","agentId":"planner","readOnly":true,"reason":"Eco: é só uma análise, sem alterar arquivos."}"#.into();
    }
    if has(&["rode os testes", "run the tests"]) && has_agent("tester") {
        return r#"{"kind":"onlyAgent","agentId":"tester","reason":"Eco: o pedido é só rodar os testes."}"#.into();
    }
    if has(&["continue", "continuar"]) {
        let resume = prompt.split("\n\n").find(|section| section.contains("after: ")).and_then(|section| {
            let line = section.lines().find(|line| line.contains("after: "))?;
            let agent = line.split('"').nth(1)?;
            let mode = line.rsplit("after: ").next()?.split(',').next()?.trim();
            Some(format!(r#"{{"kind":"resume","agentId":"{agent}","after":"{mode}","reason":"Eco: continua a execução parada."}}"#))
        });
        if let Some(resume) = resume {
            return resume;
        }
    }
    r#"{"kind":"wholeQueue","reason":"Eco: um pedido de trabalho completo."}"#.into()
}

/// A decisão do Eco quando algo dá errado, previsível pelas palavras do pedido (o último bloco do texto): falha simulada,
/// pedir o usuário, replanejar com o Planejador ou, senão, o Desenvolvedor (o primeiro que pode receber, sem ele).
fn recovery_reply(prompt: &str) -> String {
    let request = prompt.rsplit("\n\n").next().unwrap_or(prompt).to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| request.contains(word));
    let candidates: Vec<&str> = prompt.lines().filter_map(|line| line.strip_prefix("- agentId \"")?.split('"').next()).collect();
    if has(&["falhe a recuperação", "fail the recovery"]) {
        return tr("Não sei dizer.", "I can't tell.").into();
    }
    if has(&["pergunte ao usuário", "ask the user"]) {
        return r#"{"kind":"askUser","reason":"Eco: falta uma decisão sua."}"#.into();
    }
    let target = if has(&["replaneje", "replan"]) && candidates.contains(&"planner") {
        "planner"
    } else if candidates.contains(&"developer") {
        "developer"
    } else {
        candidates.first().copied().unwrap_or("developer")
    };
    let reason = if target == "planner" { "Eco: o problema é do plano." } else { "Eco: o problema é da implementação." };
    format!(r#"{{"kind":"sendTo","agentId":"{target}","reason":"{reason}"}}"#)
}

/// Prefixos com que o histórico envia um arquivo de texto anexado (em português e em inglês).
const TEXT_FILE_PREFIXES: [&str; 2] = ["<arquivo nome=\"", "<file name=\""];

/// O nome do arquivo de texto anexado, se o bloco for um.
fn text_file_name(text: &str) -> Option<&str> {
    let rest = TEXT_FILE_PREFIXES.iter().find_map(|prefix| text.strip_prefix(prefix))?;
    rest.split('"').next()
}

fn last_user_blocks(request: &ChatRequest) -> &[ContentBlock] {
    request.messages.iter().rev().find(|m| m.role == Role::User).map(|m| m.content.as_slice()).unwrap_or_default()
}

fn last_user_text(request: &ChatRequest) -> &str {
    last_user_blocks(request)
        .iter()
        .rev()
        .find_map(|b| match b {
            ContentBlock::Text(text) if text_file_name(text).is_none() => Some(text.as_str()),
            _ => None,
        })
        .unwrap_or("")
}

/// Uma linha por arquivo recebido na última mensagem, com o tipo e o tamanho que chegaram ao provedor.
fn attachments_line(request: &ChatRequest) -> String {
    let files: Vec<String> = last_user_blocks(request)
        .iter()
        .filter_map(|b| match b {
            ContentBlock::Image { media_type, data } => {
                Some(format!("- {} ({media_type}, {} bytes)", tr("imagem", "image"), data.0.len()))
            }
            ContentBlock::Document { name, data, .. } => Some(format!("- PDF **{name}** ({} bytes)", data.0.len())),
            ContentBlock::Text(text) => text_file_name(text).map(|name| {
                let lines = text.lines().count().saturating_sub(2);
                match locale() {
                    Locale::PtBr => format!("- arquivo de texto **{name}** ({lines} linhas)"),
                    Locale::En => format!("- text file **{name}** ({lines} lines)"),
                }
            }),
            _ => None,
        })
        .collect();
    if files.is_empty() { String::new() } else { format!("{}\n\n{}\n\n", tr("Arquivos recebidos:", "Files received:"), files.join("\n")) }
}

/// Resposta curta de um agente da fila, sem rede: o papel, a etapa e, quando a etapa decide, o veredito.
/// O Testador da fila, num pedido com o gatilho de falha.
fn fails_as_demo(request: &ChatRequest) -> bool {
    let is_tester = request.system_prompt.as_deref().is_some_and(|p| is_orchestration(p) && mentions(p, &DEMO_TEST_TASKS));
    let failure_triggers = [DEMO_FAILURE_TRIGGER, DEMO_FAILURE_TRIGGER_EN];
    is_tester && latest_user_request(request).is_some_and(|text| mentions(&text.to_lowercase(), &failure_triggers))
}

/// Só o último pedido do usuário conta: respostas dos agentes vêm marcadas com "[Agente · etapa]" e o turno final é o
/// lembrete da vez; assim um pedido antigo com o gatilho não vale para as execuções seguintes.
fn latest_user_request(request: &ChatRequest) -> Option<&String> {
    request
        .messages
        .iter()
        .filter(|m| m.role == Role::User)
        .flat_map(|m| &m.content)
        .filter_map(|b| match b {
            ContentBlock::Text(text) if !text.starts_with('[') && text != YOUR_TURN && text != YOUR_TURN_EN => Some(text),
            _ => None,
        })
        .last()
}

/// A linha de veredito que a instrução da etapa pede (a do idioma em uso primeiro): a demonstração responde com ela.
fn requested_verdict_marker(system: &str) -> Option<&'static VerdictMarker> {
    std::iter::once(verdict_marker()).chain(VERDICT_MARKERS.iter()).find(|marker| system.contains(marker.prefix))
}

/// A linha do resultado que a instrução da etapa pede (a do idioma em uso primeiro).
fn requested_result_marker(system: &str) -> Option<&'static ResultMarker> {
    std::iter::once(result_marker()).chain(RESULT_MARKERS.iter()).find(|marker| system.contains(&format!("`{} ", marker.prefix)))
}

/// Linha do resultado da demonstração, quando a etapa pede: com o gatilho, uma pergunta (bloco question) e a dúvida;
/// senão, pronto.
fn demo_result_line(system: &str, simulates_doubt: bool) -> String {
    let Some(marker) = requested_result_marker(system) else { return String::new() };
    if !simulates_doubt {
        return format!("\n\n{} {}", marker.prefix, marker.ready);
    }
    let question = match locale() {
        Locale::PtBr => r#"Dúvida simulada: qual caminho seguir? Recomendo o primeiro.

```question
[{ "question": "Qual caminho seguir?", "kind": "single", "options": [{ "label": "Manter o nome atual", "description": "Recomendado" }, { "label": "Renomear" }], "allowOther": true }]
```"#,
        Locale::En => r#"Simulated doubt: which way should I go? I recommend the first one.

```question
[{ "question": "Which way should I go?", "kind": "single", "options": [{ "label": "Keep the current name", "description": "Recommended" }, { "label": "Rename" }], "allowOther": true }]
```"#,
    };
    format!("\n\n{question}\n\n{} {}", marker.prefix, marker.doubts)
}

/// A linha de bloqueio que a instrução da etapa pede (a do idioma em uso primeiro).
fn requested_blocker_marker(system: &str) -> Option<&'static BlockerMarker> {
    std::iter::once(blocker_marker()).chain(BLOCKER_MARKERS.iter()).find(|marker| system.contains(marker.prefix))
}

fn orchestration_reply(request: &ChatRequest, system: &str) -> String {
    let role = system.lines().next().unwrap_or_default();
    let effort_word = tr("esforço", "effort");
    let effort = request.effort.as_ref().map(|e| format!(" · {effort_word} `{}`", e.key())).unwrap_or_default();
    let latest_request = latest_user_request(request).map(|text| text.to_lowercase());
    let reject = latest_request.as_deref().is_some_and(|text| mentions(text, &[DEMO_REJECT_TRIGGER, DEMO_REJECT_TRIGGER_EN]));
    let simulates_blocker = latest_request.as_deref().is_some_and(|text| mentions(text, &[DEMO_BLOCKER_TRIGGER, DEMO_BLOCKER_TRIGGER_EN]));
    let simulates_doubt = latest_request.as_deref().is_some_and(|text| mentions(text, &[DEMO_DOUBT_TRIGGER, DEMO_DOUBT_TRIGGER_EN]));
    let demo_mode = tr("**Modo demonstração**", "**Demo mode**");
    if let Some(reply) = demo_blocker_reply(system, simulates_blocker) {
        return format!("{demo_mode} - {reply}");
    }
    let verdict = match requested_verdict_marker(system) {
        None => String::new(),
        Some(marker) if reject => {
            let finding = match locale() {
                Locale::PtBr => format!("Apontamento simulado: o pedido pediu \"{DEMO_REJECT_TRIGGER}\"."),
                Locale::En => format!("Simulated finding: the request asked to \"{DEMO_REJECT_TRIGGER_EN}\"."),
            };
            format!("\n\n{finding}\n\n{} {}", marker.prefix, marker.rejected)
        }
        Some(marker) => format!("\n\n{} {}", marker.prefix, marker.approved),
    };
    let repositories = latest_user_request(request).and_then(|text| demo_repositories_block(system, text)).unwrap_or_default();
    let result = demo_result_line(system, simulates_doubt);
    match locale() {
        Locale::PtBr => format!(
            "**Modo demonstração** - resposta simulada deste agente na fila{effort}.\n\n\
Papel: _{role}_\n\n\
Com um provedor conectado, aqui viria o trabalho real da etapa (plano, código, testes ou avaliação).{repositories}{result}{verdict}"
        ),
        Locale::En => format!(
            "**Demo mode** - simulated reply from this agent in the queue{effort}.\n\n\
Role: _{role}_\n\n\
With a connected provider, the real work of the step would come here (plan, code, tests or review).{repositories}{result}{verdict}"
        ),
    }
}

/// Bloqueio da demonstração: pela instrução da etapa, o Desenvolvedor avisa o bloqueio (com o gatilho) e quem resolve
/// pergunta ao usuário (com o gatilho) ou devolve ao Desenvolvedor (depois da resposta).
fn demo_blocker_reply(system: &str, simulates_blocker: bool) -> Option<String> {
    let marker = requested_blocker_marker(system)?;
    let line = |word: &str| format!("{} {word}", marker.prefix);
    if system.contains(&line(marker.ask)) {
        return Some(if simulates_blocker {
            let question = tr(
                "pergunta simulada: qual das opções o Desenvolvedor deve seguir? Recomendo a primeira.",
                "simulated question: which of the options should the Developer follow? I recommend the first one.",
            );
            format!("{question}\n\n{}", line(marker.ask))
        } else {
            let decision =
                tr("decisão simulada: siga pela opção que o usuário respondeu.", "simulated decision: follow the option the user answered.");
            format!("{decision}\n\n{}", line(marker.resolved))
        });
    }
    if simulates_blocker && system.contains(&line(marker.found)) {
        let blocker = tr(
            "bloqueio simulado: falta uma informação que o plano não previu.",
            "simulated blocker: a piece of information the plan did not foresee is missing.",
        );
        return Some(format!("{blocker}\n\n{}", line(marker.found)));
    }
    None
}

/// Planejador da demonstração: com "repositório" no pedido, escolhe o primeiro projeto com pasta local da lista que recebeu
/// (para ver o cartão do plano sem gastar tokens). Sem a palavra, não escolhe nada: aprovar criaria uma cópia de verdade.
fn demo_repositories_block(system: &str, request: &str) -> Option<String> {
    let block = format!("```{REPOSITORIES_BLOCK}");
    if !system.contains(&block) || !mentions(&request.to_lowercase(), &REPOSITORY_WORDS) {
        return None;
    }
    let project = system
        .lines()
        .skip_while(|line| !LOCAL_PROJECTS_HEADINGS.iter().any(|heading| line.starts_with(heading)))
        .skip(1)
        .find_map(|line| {
            let (project, _) = line.strip_prefix("- ")?.split_once(": ")?;
            Some(project.to_string())
        })?;
    Some(format!("\n\n{block}\n[{{\"project\": \"{project}\", \"branch\": \"demo/orquestra\"}}]\n```"))
}

fn echo_reply(request: &ChatRequest, last_user: &str) -> String {
    let quoted: String = last_user.lines().map(|l| format!("> {l}\n")).collect();
    let files = attachments_line(request);
    let user_turns = request.messages.iter().filter(|m| m.role == Role::User).count();
    let role = request.system_prompt.as_deref().map(|p| p.lines().next().unwrap_or(""));
    let effort = request.effort.as_ref().map(|e| e.key());
    match locale() {
        Locale::PtBr => {
            let agent_line = role.map(|role| format!("Papel do agente ativo: _{role}_\n\n")).unwrap_or_default();
            let effort_line = effort.map(|key| format!("Esforço pedido: `{key}`\n\n")).unwrap_or_default();
            format!(
                "**Modo demonstração** - esta resposta veio do núcleo Rust via JSON-RPC, em streaming.\n\n\
Você escreveu:\n\n{quoted}\n\
{files}\
{agent_line}\
{effort_line}\
Esta é a sua mensagem nº {user_turns} nesta conversa. Para respostas de verdade, escolha um provedor \
conectado no seletor abaixo da caixa de mensagem:\n\n\
| Provedor | Roda pela | Requisito |\n\
|---|---|---|\n\
| Claude | Claude Code CLI | assinatura do Claude |\n\
| GPT / Codex | Codex CLI | assinatura do ChatGPT |\n\n\
Exemplo de bloco de código renderizado:\n\n\
{ECHO_CODE_SAMPLE}\n\n\
Use o botão de parar para testar o cancelamento."
            )
        }
        Locale::En => {
            let agent_line = role.map(|role| format!("Active agent's role: _{role}_\n\n")).unwrap_or_default();
            let effort_line = effort.map(|key| format!("Requested effort: `{key}`\n\n")).unwrap_or_default();
            format!(
                "**Demo mode** - this reply came from the Rust core over JSON-RPC, streamed.\n\n\
You wrote:\n\n{quoted}\n\
{files}\
{agent_line}\
{effort_line}\
This is your message no. {user_turns} in this conversation. For real replies, choose a connected provider \
in the selector below the message box:\n\n\
| Provider | Runs through | Requirement |\n\
|---|---|---|\n\
| Claude | Claude Code CLI | Claude subscription |\n\
| GPT / Codex | Codex CLI | ChatGPT subscription |\n\n\
Sample rendered code block:\n\n\
{ECHO_CODE_SAMPLE}\n\n\
Use the stop button to test cancelling."
            )
        }
    }
}

/// Bloco de código da resposta de eco (igual nos dois idiomas).
const ECHO_CODE_SAMPLE: &str = "```rust\n\
#[async_trait]\n\
pub trait LlmProvider: Send + Sync {\n    \
fn info(&self) -> ProviderInfo;\n    \
async fn stream_chat(&self, request: ChatRequest, sink: &dyn TokenSink, cancel: &CancelSignal)\n        \
-> Result<ChatOutcome, String>;\n\
}\n\
```";

/// Uma amostra de cada formato que o chat desenha (os mesmos que a instrução de formatos ensina aos modelos).
const FORMAT_SHOWCASE_PT_BR: &str = r#"**Modo demonstração** - amostra dos formatos que o chat desenha.

## Tabela e fórmula

| Fase | Entrega | Status |
|---|---|---|
| 1 | Provedores reais | ✅ |
| 2 | Histórico em SQLite | ⏳ |

Custo estimado: $C = \sum_{i=1}^{n} t_i \cdot p_i$, e em bloco:

$$
\text{latência média} = \frac{1}{n}\sum_{i=1}^{n} \left(t_{\text{fim},i} - t_{\text{início},i}\right)
$$

## Código

```rust
fn main() {
    let agentes = ["Planejador", "Desenvolvedor", "Testador", "Revisor"];
    println!("{}", agentes.join(" -> "));
}
```

## Fluxograma (Mermaid)

```mermaid
flowchart LR
  P[Planejador] --> D[Desenvolvedor]
  D --> T{Testes passaram?}
  T -- sim --> R[Revisor]
  T -- não --> D
```

## Sequência (Mermaid)

```mermaid
sequenceDiagram
  participant U as Usuário
  participant N as Núcleo
  participant L as LLM
  U->>N: chat.send
  N->>L: stream_chat
  L-->>N: deltas
  N-->>U: chat.delta
```

## Classes / UML (Mermaid)

```mermaid
classDiagram
  class LlmProvider {
    <<trait>>
    +id() str
    +stream_chat(request) ChatOutcome
  }
  LlmProvider <|.. AnthropicProvider
  LlmProvider <|.. OpenAiProvider
  LlmProvider <|.. DemoProvider
```

## Grafo (Graphviz)

```dot
digraph camadas {
  rankdir=LR;
  node [shape=box, style=rounded];
  Interface -> Núcleo [label="JSON-RPC"];
  Núcleo -> Provedores;
  Núcleo -> Armazenamento;
}
```

## Gráfico (ECharts)

```chart
{
  "title": { "text": "Tokens por agente" },
  "tooltip": { "trigger": "axis" },
  "legend": { "data": ["Entrada", "Saída"], "bottom": 0 },
  "xAxis": { "type": "category", "data": ["Planejador", "Desenvolvedor", "Testador", "Revisor"] },
  "yAxis": { "type": "value" },
  "series": [
    { "name": "Entrada", "type": "bar", "data": [1200, 5400, 2100, 3300] },
    { "name": "Saída", "type": "line", "smooth": true, "data": [800, 4100, 900, 1500] }
  ]
}
```

## Pergunta

```question
[
  { "question": "Qual banco usar para o histórico?", "kind": "single", "options": [{ "label": "SQLite", "description": "Arquivo local, sem servidor" }, { "label": "PostgreSQL", "description": "Servidor dedicado" }], "allowOther": true },
  { "question": "Quais provedores testar primeiro?", "kind": "multiple", "options": ["Claude", "GPT / Codex", "Ambos em paralelo"] },
  { "question": "Alguma observação?", "kind": "text", "placeholder": "Escreva o que quiser" }
]
```
"#;

const FORMAT_SHOWCASE_EN: &str = r#"**Demo mode** - a sample of the formats the chat renders.

## Table and formula

| Phase | Deliverable | Status |
|---|---|---|
| 1 | Real providers | ✅ |
| 2 | History in SQLite | ⏳ |

Estimated cost: $C = \sum_{i=1}^{n} t_i \cdot p_i$, and as a block:

$$
\text{average latency} = \frac{1}{n}\sum_{i=1}^{n} \left(t_{\text{end},i} - t_{\text{start},i}\right)
$$

## Code

```rust
fn main() {
    let agents = ["Planner", "Developer", "Tester", "Reviewer"];
    println!("{}", agents.join(" -> "));
}
```

## Flowchart (Mermaid)

```mermaid
flowchart LR
  P[Planner] --> D[Developer]
  D --> T{Tests passed?}
  T -- yes --> R[Reviewer]
  T -- no --> D
```

## Sequence (Mermaid)

```mermaid
sequenceDiagram
  participant U as User
  participant N as Core
  participant L as LLM
  U->>N: chat.send
  N->>L: stream_chat
  L-->>N: deltas
  N-->>U: chat.delta
```

## Classes / UML (Mermaid)

```mermaid
classDiagram
  class LlmProvider {
    <<trait>>
    +id() str
    +stream_chat(request) ChatOutcome
  }
  LlmProvider <|.. AnthropicProvider
  LlmProvider <|.. OpenAiProvider
  LlmProvider <|.. DemoProvider
```

## Graph (Graphviz)

```dot
digraph layers {
  rankdir=LR;
  node [shape=box, style=rounded];
  Interface -> Core [label="JSON-RPC"];
  Core -> Providers;
  Core -> Storage;
}
```

## Chart (ECharts)

```chart
{
  "title": { "text": "Tokens per agent" },
  "tooltip": { "trigger": "axis" },
  "legend": { "data": ["Input", "Output"], "bottom": 0 },
  "xAxis": { "type": "category", "data": ["Planner", "Developer", "Tester", "Reviewer"] },
  "yAxis": { "type": "value" },
  "series": [
    { "name": "Input", "type": "bar", "data": [1200, 5400, 2100, 3300] },
    { "name": "Output", "type": "line", "smooth": true, "data": [800, 4100, 900, 1500] }
  ]
}
```

## Question

```question
[
  { "question": "Which database should the history use?", "kind": "single", "options": [{ "label": "SQLite", "description": "Local file, no server" }, { "label": "PostgreSQL", "description": "Dedicated server" }], "allowOther": true },
  { "question": "Which providers should be tested first?", "kind": "multiple", "options": ["Claude", "GPT / Codex", "Both in parallel"] },
  { "question": "Any notes?", "kind": "text", "placeholder": "Write whatever you like" }
]
```
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::{AgentWorkspace, PromptMessage};
    use crate::domain::locale::with_locale;

    fn request(system: Option<&str>, user: &str) -> ChatRequest {
        ChatRequest {
            model: "demo-echo".into(),
            system_prompt: system.map(String::from),
            messages: vec![PromptMessage::text(Role::User, user)],
            tools: None,
            effort: None,
            workspace: AgentWorkspace::default(),
        }
    }

    #[test]
    fn replies_with_the_markers_the_step_asked_for_in_each_language() {
        let pt_tester = format!("Testador\n{ORCHESTRATION_HEADING}\nTermine com {} {} ou {}.", "VEREDITO:", "APROVADO", "REPROVADO");
        let reply = compose_reply(&request(Some(&pt_tester), "crie a função e reprove sempre"));
        assert!(reply.starts_with("**Modo demonstração** - resposta simulada"), "{reply}");
        assert!(reply.ends_with("VEREDITO: REPROVADO"), "{reply}");

        let en_tester = format!("Tester\n{ORCHESTRATION_HEADING_EN}\nEnd with VERDICT: APPROVED or REJECTED.");
        let reply = with_locale(Locale::En, || compose_reply(&request(Some(&en_tester), "build it")));
        assert!(reply.starts_with("**Demo mode** - simulated reply"), "{reply}");
        assert!(reply.ends_with("VERDICT: APPROVED"), "{reply}");
        let rejected = with_locale(Locale::En, || compose_reply(&request(Some(&en_tester), "build it and always reject")));
        assert!(rejected.ends_with("VERDICT: REJECTED"), "{rejected}");
    }

    #[test]
    fn answers_the_result_line_only_when_the_step_asks_and_simulates_a_doubt() {
        let developer = format!("Desenvolvedor\n{ORCHESTRATION_HEADING}\nEscreva no fim `RESULTADO: PRONTO` ou `RESULTADO: DÚVIDAS`.");
        assert!(compose_reply(&request(Some(&developer), "crie a função")).ends_with("RESULTADO: PRONTO"));
        let doubt = compose_reply(&request(Some(&developer), "crie e simule uma dúvida"));
        assert!(doubt.contains("```question") && doubt.ends_with("RESULTADO: DÚVIDAS"), "{doubt}");
        let without = format!("Desenvolvedor\n{ORCHESTRATION_HEADING}\nFaça.");
        assert!(!compose_reply(&request(Some(&without), "crie e simule uma dúvida")).contains("RESULTADO"));
        let en = format!("Developer\n{ORCHESTRATION_HEADING_EN}\nWrite `RESULT: READY` or `RESULT: QUESTIONS`.");
        let reply = with_locale(Locale::En, || compose_reply(&request(Some(&en), "do it and simulate a doubt")));
        assert!(reply.contains("Which way") && reply.ends_with("RESULT: QUESTIONS"), "{reply}");
    }

    #[test]
    fn simulates_a_blocker_with_the_english_markers() {
        let developer = format!("Developer\n{ORCHESTRATION_HEADING_EN}\nIf blocked, end with BLOCKER: FOUND.");
        let reply = with_locale(Locale::En, || compose_reply(&request(Some(&developer), "do it and simulate a blocker")));
        assert!(reply.starts_with("**Demo mode** - simulated blocker"), "{reply}");
        assert!(reply.ends_with("BLOCKER: FOUND"), "{reply}");
        let pt_developer = format!("Desenvolvedor\n{ORCHESTRATION_HEADING}\nSe travar, termine com BLOQUEIO: ENCONTRADO.");
        let reply = compose_reply(&request(Some(&pt_developer), "faça e simule um bloqueio"));
        assert!(reply.ends_with("BLOQUEIO: ENCONTRADO"), "{reply}");
    }

    #[test]
    fn echo_and_showcase_follow_the_language() {
        assert!(compose_reply(&request(None, "oi")).starts_with("**Modo demonstração** - esta resposta veio do núcleo Rust"));
        let echo = with_locale(Locale::En, || compose_reply(&request(None, "hi")));
        assert!(echo.starts_with("**Demo mode** - this reply came from the Rust core"), "{echo}");
        assert!(compose_reply(&request(None, "mostre os formatos")).starts_with(FORMAT_SHOWCASE_PT_BR));
        assert_eq!(with_locale(Locale::En, || compose_reply(&request(None, "show the formats"))), FORMAT_SHOWCASE_EN);
    }
}
