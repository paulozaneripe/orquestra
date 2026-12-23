//! Histórico de conversas em SQLite (`orquestra.db` na pasta de dados): WAL, migrações versionadas e busca FTS5.
//! O banco é embutido no binário (rusqlite com `bundled`): nada a instalar na máquina.
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{DateTime, Utc};
use rusqlite::types::Type;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};

use crate::application::ports::{AttachmentStore, Binary, ConversationRepository, ToolCallLog};
use crate::domain::attachment::{AttachmentInfo, AttachmentKind};
use crate::domain::effort::{Effort, PermissionMode};
use crate::domain::locale::{locale, tr, Locale};
use crate::domain::orchestration::{ReturnPoint, Run, RunKind, RunStatus, StepKind, Verdict};
use crate::domain::repository::RunRepository;
use crate::domain::run_overview::{RunOverview, RunStep};
use crate::domain::tools::{
    interrupted_approval, interrupted_call, PreviewFormat, ToolAccess, ToolActivity, ToolCallStatus, ToolFamily, ToolPreview,
};
use crate::domain::conversation::{
    Conversation, ConversationCursor, ConversationPage, ConversationSearchHit, ConversationSummary, ConversationView, Message,
    MessagePage, MessageStatus, Role, SnippetPart, TitleSource,
};

/// Migrações em ordem; a versão aplicada fica em `PRAGMA user_version`. Nunca editar uma já publicada: criar a próxima.
const MIGRATIONS: &[(&str, &str)] = &[("0001_conversas_mensagens_busca", MIGRATION_0001), ("0002_anexos", MIGRATION_0002), ("0003_esforco_permissao_contexto", MIGRATION_0003), ("0004_orquestracao", MIGRATION_0004), ("0005_repositorios_da_execucao", MIGRATION_0005), ("0006_tipo_da_execucao", MIGRATION_0006), ("0007_bloqueios_da_execucao", MIGRATION_0007), ("0008_publicacao_confirmada", MIGRATION_0008), ("0009_volta_depois_do_agente", MIGRATION_0009), ("0010_fila_que_publica", MIGRATION_0010), ("0011_chamadas_de_ferramenta", MIGRATION_0011), ("0012_servidor_da_chamada", MIGRATION_0012), ("0013_publicacao_anterior_do_pedido", MIGRATION_0013), ("0014_quem_resolve_escolhido", MIGRATION_0014), ("0015_fluxo_e_resultado_aguardando", MIGRATION_0015), ("0016_escopo_do_pedido", MIGRATION_0016), ("0017_pedido_so_de_consulta", MIGRATION_0017), ("0018_quando_der_errado", MIGRATION_0018), ("0019_voltas_sem_o_usuario", MIGRATION_0019)];

/// `seq INTEGER PRIMARY KEY` é o rowid estável que o índice FTS usa (um VACUUM não o renumera); `id` é o UUID público.
/// Datas em microssegundos UTC. A busca usa índices FTS5 de conteúdo externo, mantidos por triggers.
const MIGRATION_0001: &str = r#"
CREATE TABLE conversations (
    seq INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL,
    title_source TEXT NOT NULL,
    title_attempts INTEGER NOT NULL DEFAULT 0,
    agent_id TEXT NOT NULL,
    queue_id TEXT,
    provider_id TEXT NOT NULL,
    model TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX conversations_recent ON conversations (updated_at DESC, id DESC);

CREATE TABLE messages (
    seq INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    conversation_id TEXT NOT NULL REFERENCES conversations (id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    role TEXT NOT NULL,
    content TEXT NOT NULL,
    status TEXT NOT NULL,
    provider_id TEXT,
    model TEXT,
    created_at INTEGER NOT NULL
);
CREATE INDEX messages_by_conversation ON messages (conversation_id, position);
CREATE INDEX messages_streaming ON messages (status) WHERE status = 'streaming';

CREATE VIRTUAL TABLE conversations_fts USING fts5 (
    title, content = 'conversations', content_rowid = 'seq', tokenize = 'unicode61 remove_diacritics 2'
);
CREATE TRIGGER conversations_fts_insert AFTER INSERT ON conversations BEGIN
    INSERT INTO conversations_fts (rowid, title) VALUES (new.seq, new.title);
END;
CREATE TRIGGER conversations_fts_delete AFTER DELETE ON conversations BEGIN
    INSERT INTO conversations_fts (conversations_fts, rowid, title) VALUES ('delete', old.seq, old.title);
END;
CREATE TRIGGER conversations_fts_update AFTER UPDATE OF title ON conversations WHEN old.title IS NOT new.title BEGIN
    INSERT INTO conversations_fts (conversations_fts, rowid, title) VALUES ('delete', old.seq, old.title);
    INSERT INTO conversations_fts (rowid, title) VALUES (new.seq, new.title);
END;

CREATE VIRTUAL TABLE messages_fts USING fts5 (
    content, content = 'messages', content_rowid = 'seq', tokenize = 'unicode61 remove_diacritics 2'
);
CREATE TRIGGER messages_fts_insert AFTER INSERT ON messages BEGIN
    INSERT INTO messages_fts (rowid, content) VALUES (new.seq, new.content);
END;
CREATE TRIGGER messages_fts_delete AFTER DELETE ON messages BEGIN
    INSERT INTO messages_fts (messages_fts, rowid, content) VALUES ('delete', old.seq, old.content);
END;
CREATE TRIGGER messages_fts_update AFTER UPDATE OF content ON messages WHEN old.content IS NOT new.content BEGIN
    INSERT INTO messages_fts (messages_fts, rowid, content) VALUES ('delete', old.seq, old.content);
    INSERT INTO messages_fts (rowid, content) VALUES (new.seq, new.content);
END;
"#;

/// Anexos: o conteúdo fica no próprio banco (um arquivo só para backup e nada solto na pasta de dados).
/// `message_id` nulo = pendente (no compositor, ainda não enviado); ao apagar a mensagem ou a conversa, o anexo sai junto.
const MIGRATION_0002: &str = r#"
CREATE TABLE attachments (
    seq INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    message_id TEXT REFERENCES messages (id) ON DELETE CASCADE,
    position INTEGER NOT NULL DEFAULT 0,
    name TEXT NOT NULL,
    media_type TEXT NOT NULL,
    kind TEXT NOT NULL,
    size_bytes INTEGER NOT NULL,
    data BLOB NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX attachments_by_message ON attachments (message_id, position);
"#;

/// Esforço, modo de permissão e contexto ocupado da conversa. Conversas anteriores ficam nos padrões
/// (esforço médio, ignorar permissões) e sem medida de contexto até a próxima resposta.
const MIGRATION_0003: &str = r#"
ALTER TABLE conversations ADD COLUMN effort TEXT NOT NULL DEFAULT 'medium';
ALTER TABLE conversations ADD COLUMN permission_mode TEXT NOT NULL DEFAULT 'bypassPermissions';
ALTER TABLE conversations ADD COLUMN context_tokens INTEGER;
"#;

/// Orquestração (Fase 4): cada resposta de agente diz quem escreveu, em que execução e etapa, o veredito e o contexto
/// ocupado. A execução guarda os agentes do início e a posição do próximo, para parar no plano e continuar depois.
/// Mensagens anteriores ficam sem agente (respostas do chat livre ou do primeiro agente da fila, antes da Fase 4).
/// `seq` ordena as execuções da conversa (o id é UUID v4, sem ordem).
const MIGRATION_0004: &str = r#"
ALTER TABLE messages ADD COLUMN agent_id TEXT;
ALTER TABLE messages ADD COLUMN run_id TEXT;
ALTER TABLE messages ADD COLUMN step TEXT;
ALTER TABLE messages ADD COLUMN verdict TEXT;
ALTER TABLE messages ADD COLUMN context_tokens INTEGER;

CREATE TABLE runs (
    seq INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    conversation_id TEXT NOT NULL REFERENCES conversations (id) ON DELETE CASCADE,
    status TEXT NOT NULL,
    agent_ids TEXT NOT NULL,
    next_index INTEGER NOT NULL,
    developer_returns INTEGER NOT NULL,
    max_developer_returns INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX runs_by_conversation ON runs (conversation_id, seq);
"#;

/// Repositórios da execução (projeto, branch, pasta e cópia isolada) em JSON: uma lista curta, lida sempre junto com a
/// execução.
const MIGRATION_0005: &str = r#"
ALTER TABLE runs ADD COLUMN repositories TEXT NOT NULL DEFAULT '[]';
"#;

/// Execuções gravadas antes da entrega eram todas do pedido pela fila.
const MIGRATION_0006: &str = r#"
ALTER TABLE runs ADD COLUMN kind TEXT NOT NULL DEFAULT 'task';
"#;

/// Bloqueios do Desenvolvedor: execuções gravadas antes não tinham bloqueio (nem quem os resolvesse).
const MIGRATION_0007: &str = r#"
ALTER TABLE runs ADD COLUMN blocker_returns INTEGER NOT NULL DEFAULT 0;
ALTER TABLE runs ADD COLUMN max_blocker_returns INTEGER NOT NULL DEFAULT 2;
ALTER TABLE runs ADD COLUMN blocker_resolver_id TEXT;
ALTER TABLE runs ADD COLUMN has_open_blocker INTEGER NOT NULL DEFAULT 0;
"#;

/// Agentes depois do Publicador (11/12): a publicação confirmada fica marcada. As gravadas antes terminavam no Publicador,
/// e a confirmação era o fim da execução: as entregues contam como publicadas.
const MIGRATION_0008: &str = r#"
ALTER TABLE runs ADD COLUMN published INTEGER NOT NULL DEFAULT 0;
UPDATE runs SET published = 1 WHERE kind = 'delivery' AND status = 'delivered';
"#;

/// Mensagem a um agente com volta (11/12): para onde a execução volta depois dele. Nenhuma gravada antes tinha volta.
/// Fila sem o Publicador não publica (13/12): toda execução gravada antes podia publicar.
const MIGRATION_0010: &str = r#"
ALTER TABLE runs ADD COLUMN publishes INTEGER NOT NULL DEFAULT 1;
"#;

const MIGRATION_0009: &str = r#"
ALTER TABLE runs ADD COLUMN return_index INTEGER;
ALTER TABLE runs ADD COLUMN return_status TEXT;
"#;

/// Chamadas de ferramenta (13/12): a última situação de cada uma, pelo id. A mensagem dona é a resposta do agente; a
/// conversa entra para a chamada sair junto quando a conversa é apagada. `seq` guarda a ordem em que começaram.
/// Conversas gravadas antes não têm chamadas: elas só existiam na tela.
const MIGRATION_0011: &str = r#"
CREATE TABLE tool_calls (
    seq INTEGER PRIMARY KEY,
    call_id TEXT NOT NULL UNIQUE,
    conversation_id TEXT NOT NULL REFERENCES conversations (id) ON DELETE CASCADE,
    message_id TEXT NOT NULL,
    family TEXT NOT NULL,
    tool TEXT NOT NULL,
    access TEXT NOT NULL,
    status TEXT NOT NULL,
    arguments TEXT NOT NULL,
    preview_summary TEXT,
    preview_content TEXT,
    preview_format TEXT,
    detail TEXT,
    started_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX tool_calls_by_message ON tool_calls (message_id, seq);
"#;

/// Nome do servidor MCP personalizado que respondeu à chamada (família `mcp`); as chamadas anteriores ficam sem.
const MIGRATION_0012: &str = r#"
ALTER TABLE tool_calls ADD COLUMN source TEXT;
"#;

/// Publicação confirmada que veio antes do pedido (14/12), em JSON (`PreviousPublication`). Nos pedidos já gravados, a
/// execução logo antes deles, se ela é uma publicação confirmada.
const MIGRATION_0013: &str = r#"
ALTER TABLE runs ADD COLUMN previous_publication TEXT;
UPDATE runs SET previous_publication = (
    SELECT CASE WHEN p.kind = 'delivery' AND p.published = 1 THEN json_object('runId', p.id, 'agentIds', json(p.agent_ids)) END
    FROM runs p WHERE p.conversation_id = runs.conversation_id AND p.seq < runs.seq ORDER BY p.seq DESC LIMIT 1
) WHERE kind = 'task';
"#;

/// Quem o usuário escolheu para resolver um bloqueio do Desenvolvedor (18/12). Nenhuma execução gravada antes tinha.
const MIGRATION_0014: &str = r#"
ALTER TABLE runs ADD COLUMN chosen_resolver_id TEXT;
"#;

/// Fluxo da fila no início da execução (`QueueFlow`, em JSON) e o resultado que espera a aprovação do usuário
/// (`AwaitingStep`, em JSON) (19/12). As execuções gravadas antes ficam sem fluxo e leem o padrão.
const MIGRATION_0015: &str = r#"
ALTER TABLE runs ADD COLUMN flow TEXT;
ALTER TABLE runs ADD COLUMN awaiting_step TEXT;
"#;

/// Pedido dirigido a um agente (`RequestScope`, em JSON): a fatia da fila que a execução leva (19/12). As execuções
/// gravadas antes ficam sem escopo: eram da fila inteira.
const MIGRATION_0016: &str = r#"
ALTER TABLE runs ADD COLUMN scope TEXT;
"#;

/// Pedido só de consulta (`Run::read_only`): os agentes não alteram arquivos nem publicam. As execuções gravadas antes
/// podiam alterar. E a escolha automática que levou a mensagem do usuário (`RouteNote`, em JSON); as de antes não tinham.
const MIGRATION_0017: &str = r#"
ALTER TABLE runs ADD COLUMN read_only INTEGER NOT NULL DEFAULT 0;
ALTER TABLE messages ADD COLUMN routing TEXT;
"#;

/// "Quando der errado" (21/12): o problema que espera o usuário decidir quem refaz (`PendingRecovery`, em JSON) e o LLM do
/// Orquestrador do pedido (`OrchestratorLlm`, em JSON). As execuções gravadas antes ficam sem os dois: não esperavam isso e
/// usam o Orquestrador padrão.
const MIGRATION_0018: &str = r#"
ALTER TABLE runs ADD COLUMN pending_recovery TEXT;
ALTER TABLE runs ADD COLUMN orchestrator TEXT;
"#;

/// Voltas seguidas sem o usuário participar (`Run::unattended_returns`, 21/12). Os limites por fila saíram: `max_developer_returns`
/// (obrigatória, gravada como zero) e `max_blocker_returns` ficam na tabela sem uso.
const MIGRATION_0019: &str = r#"
ALTER TABLE runs ADD COLUMN unattended_returns INTEGER NOT NULL DEFAULT 0;
"#;

/// Marcadores que o `snippet()` do FTS5 põe em volta dos termos encontrados (caracteres de controle, nunca digitados).
const MATCH_START: char = '\u{2}';
const MATCH_END: char = '\u{3}';
/// Palavras de contexto em cada trecho da busca.
const SNIPPET_TOKENS: i64 = 14;

pub struct SqliteConversationRepository {
    connection: Mutex<Connection>,
}

impl SqliteConversationRepository {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(directory) = path.parent() {
            std::fs::create_dir_all(directory).map_err(|e| match locale() {
                Locale::PtBr => format!("não foi possível criar {}: {e}", directory.display()),
                Locale::En => format!("could not create {}: {e}", directory.display()),
            })?;
        }
        let connection = Connection::open(path).map_err(|e| match locale() {
            Locale::PtBr => format!("não foi possível abrir {}: {e}", path.display()),
            Locale::En => format!("could not open {}: {e}", path.display()),
        })?;
        Self::prepare(connection)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Self {
        Self::prepare(Connection::open_in_memory().unwrap()).unwrap()
    }

    fn prepare(mut connection: Connection) -> Result<Self, String> {
        // WAL: leitura e gravação ao mesmo tempo (o streaming não trava a lista); NORMAL é seguro em WAL.
        connection.pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get::<_, String>(0)).map_err(db)?;
        connection.pragma_update(None, "synchronous", "NORMAL").map_err(db)?;
        connection.pragma_update(None, "foreign_keys", true).map_err(db)?;
        connection.busy_timeout(Duration::from_secs(5)).map_err(db)?;
        migrate(&mut connection)?;
        Ok(Self { connection: Mutex::new(connection) })
    }
}

fn migrate(connection: &mut Connection) -> Result<(), String> {
    let applied = connection.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0)).map_err(db)? as usize;
    if applied > MIGRATIONS.len() {
        let known = MIGRATIONS.len();
        return Err(match locale() {
            Locale::PtBr => {
                format!("o histórico foi criado por uma versão mais nova do Orquestra (esquema {applied}, esta versão conhece {known})")
            }
            Locale::En => format!("the history was created by a newer version of Orquestra (schema {applied}, this version knows {known})"),
        });
    }
    for (index, (name, sql)) in MIGRATIONS.iter().enumerate().skip(applied) {
        let transaction = connection.transaction().map_err(db)?;
        transaction.execute_batch(sql).map_err(|e| format!("{} {name}: {e}", tr("migração", "migration")))?;
        transaction.pragma_update(None, "user_version", (index + 1) as i64).map_err(db)?;
        transaction.commit().map_err(db)?;
    }
    Ok(())
}

impl ConversationRepository for SqliteConversationRepository {
    fn save(&self, conversation: &Conversation) -> Result<(), String> {
        let mut connection = self.connection.lock().unwrap();
        let transaction = connection.transaction().map_err(db)?;
        write_conversation(&transaction, conversation).map_err(db)?;
        transaction.commit().map_err(db)
    }

    fn get(&self, id: &str) -> Result<Option<Conversation>, String> {
        read_conversation(&self.connection.lock().unwrap(), id).map_err(db)
    }

    fn list(&self, limit: usize, after: Option<&ConversationCursor>) -> Result<ConversationPage, String> {
        let connection = self.connection.lock().unwrap();
        // Uma a mais que o pedido só para saber se existe próxima página.
        let fetch = (limit + 1) as i64;
        let mut items: Vec<ConversationSummary> = match after {
            Some(cursor) => connection
                .prepare_cached(&format!("{SUMMARY_SELECT} WHERE (updated_at, id) < (?1, ?2) {SUMMARY_ORDER} LIMIT ?3"))
                .and_then(|mut st| st.query_map(params![micros(cursor.updated_at), cursor.id, fetch], summary_from_row)?.collect()),
            None => connection
                .prepare_cached(&format!("{SUMMARY_SELECT} {SUMMARY_ORDER} LIMIT ?1"))
                .and_then(|mut st| st.query_map(params![fetch], summary_from_row)?.collect()),
        }
        .map_err(db)?;
        let has_more = items.len() > limit;
        items.truncate(limit);
        let next_cursor = has_more
            .then(|| items.last().map(|last| ConversationCursor { updated_at: last.updated_at, id: last.id.clone() }))
            .flatten();
        Ok(ConversationPage { items, next_cursor })
    }

    fn delete(&self, id: &str) -> Result<bool, String> {
        let connection = self.connection.lock().unwrap();
        // As mensagens saem junto (ON DELETE CASCADE) e os índices de busca pelos triggers.
        connection.execute("DELETE FROM conversations WHERE id = ?1", [id]).map(|n| n > 0).map_err(db)
    }

    fn update(&self, id: &str, change: &mut dyn FnMut(&mut Conversation)) -> Result<Option<Conversation>, String> {
        let mut connection = self.connection.lock().unwrap();
        let transaction = connection.transaction().map_err(db)?;
        let Some(mut conversation) = read_conversation(&transaction, id).map_err(db)? else { return Ok(None) };
        change(&mut conversation);
        write_conversation(&transaction, &conversation).map_err(db)?;
        transaction.commit().map_err(db)?;
        Ok(Some(conversation))
    }

    fn search(&self, query: &str, limit: usize) -> Result<Vec<ConversationSearchHit>, String> {
        let Some(match_query) = fts_query(query) else { return Ok(Vec::new()) };
        let connection = self.connection.lock().unwrap();
        let mut statement = connection.prepare_cached(SEARCH_SQL).map_err(db)?;
        let hits = statement
            .query_map(params![match_query, MATCH_START.to_string(), MATCH_END.to_string(), SNIPPET_TOKENS, limit as i64], |row| {
                Ok(ConversationSearchHit {
                    conversation_id: row.get(0)?,
                    title: row.get(1)?,
                    updated_at: timestamp(row, 2)?,
                    snippet: row.get::<_, Option<String>>(3)?.map(|raw| snippet_parts(&raw)),
                })
            })
            .and_then(|rows| rows.collect())
            .map_err(db)?;
        Ok(hits)
    }

    fn close_interrupted_replies(&self) -> Result<usize, String> {
        let connection = self.connection.lock().unwrap();
        // Execuções que rodavam quando o app fechou também param; as que esperam aprovação do plano continuam esperando.
        connection
            .execute("UPDATE runs SET status = ?1 WHERE status = ?2", [RunStatus::Cancelled.key(), RunStatus::Running.key()])
            .map_err(db)?;
        // Chamadas que esperavam aprovação caíram junto com a resposta; as que rodavam não têm como saber se terminaram.
        connection
            .execute(
                "UPDATE tool_calls SET status = ?1, detail = ?2 WHERE status = ?3",
                [ToolCallStatus::Denied.key(), interrupted_approval(), ToolCallStatus::AwaitingApproval.key()],
            )
            .map_err(db)?;
        connection
            .execute(
                "UPDATE tool_calls SET status = ?1, detail = ?2 WHERE status = ?3",
                [ToolCallStatus::Failed.key(), interrupted_call(), ToolCallStatus::Running.key()],
            )
            .map_err(db)?;
        connection
            .execute("UPDATE messages SET status = ?1 WHERE status = ?2", [status_key(MessageStatus::Cancelled), status_key(MessageStatus::Streaming)])
            .map_err(db)
    }

    fn move_off_missing_queues(&self, existing_queue_ids: &[String], fallback_queue_id: &str) -> Result<usize, String> {
        let placeholders = vec!["?"; existing_queue_ids.len()].join(", ");
        let filter = if existing_queue_ids.is_empty() { String::new() } else { format!(" AND queue_id NOT IN ({placeholders})") };
        // A ordem da lista (updated_at) não muda: trocar de fila não é atividade na conversa.
        let sql = format!("UPDATE conversations SET queue_id = ? WHERE queue_id IS NOT NULL{filter}");
        let values = std::iter::once(fallback_queue_id).chain(existing_queue_ids.iter().map(String::as_str));
        self.connection.lock().unwrap().execute(&sql, rusqlite::params_from_iter(values)).map_err(db)
    }

    fn find_run(&self, conversation_id: &str, run_id: &str) -> Result<Option<Run>, String> {
        let connection = self.connection.lock().unwrap();
        connection
            .prepare_cached(&format!("SELECT {RUN_COLUMNS} FROM runs r WHERE r.conversation_id = ?1 AND r.id = ?2"))
            .and_then(|mut statement| statement.query_row([conversation_id, run_id], |row| run_from_row(row, 0)).optional())
            .map_err(db)
    }

    fn run_repositories(&self, conversation_id: &str) -> Result<Vec<RunRepository>, String> {
        let connection = self.connection.lock().unwrap();
        let mut statement = connection.prepare_cached("SELECT repositories FROM runs WHERE conversation_id = ?1 ORDER BY seq DESC").map_err(db)?;
        let rows = statement.query_map([conversation_id], |row| row.get::<_, String>(0)).map_err(db)?;
        let mut repositories = Vec::new();
        for row in rows {
            let run: Vec<RunRepository> = serde_json::from_str(&row.map_err(db)?)
                .map_err(|e| format!("{}: {e}", tr("repositórios da execução ilegíveis", "unreadable run repositories")))?;
            repositories.extend(run);
        }
        Ok(repositories)
    }

    fn get_recent(&self, id: &str, limit: usize) -> Result<Option<ConversationView>, String> {
        let connection = self.connection.lock().unwrap();
        let Some(mut conversation) = read_header(&connection, id).map_err(db)? else { return Ok(None) };
        let (messages, has_older_messages) = read_messages_before(&connection, id, i64::MAX, limit).map_err(db)?;
        let tool_calls = read_tool_calls(&connection, &messages).map_err(db)?;
        conversation.messages = messages;
        Ok(Some(ConversationView { conversation, has_older_messages, tool_calls }))
    }

    fn messages_before(&self, conversation_id: &str, before_message_id: &str, limit: usize) -> Result<MessagePage, String> {
        let connection = self.connection.lock().unwrap();
        let position: Option<i64> = connection
            .prepare_cached("SELECT position FROM messages WHERE id = ?1 AND conversation_id = ?2")
            .and_then(|mut st| st.query_row([before_message_id, conversation_id], |row| row.get(0)).optional())
            .map_err(db)?;
        let Some(position) = position else {
            return Err(match locale() {
                Locale::PtBr => format!("mensagem '{before_message_id}' não pertence à conversa"),
                Locale::En => format!("message '{before_message_id}' does not belong to the conversation"),
            });
        };
        let (messages, has_older_messages) = read_messages_before(&connection, conversation_id, position, limit).map_err(db)?;
        let tool_calls = read_tool_calls(&connection, &messages).map_err(db)?;
        Ok(MessagePage { messages, has_older_messages, tool_calls })
    }

    fn latest_runs(&self) -> Result<Vec<RunOverview>, String> {
        self.read_latest_runs().map_err(db)
    }

    fn run_steps(&self, conversation_ids: &[String]) -> Result<HashMap<String, Vec<RunStep>>, String> {
        self.read_run_steps(conversation_ids).map_err(db)
    }
}

/// A execução mais recente de cada conversa, os tokens das respostas dos agentes e o tempo de todas as execuções dela.
const LATEST_RUNS_SQL: &str = "SELECT {RUN_COLUMNS}, c.id, c.title, c.queue_id,
        (SELECT COALESCE(SUM(m.context_tokens), 0) FROM messages m WHERE m.conversation_id = c.id AND m.run_id IS NOT NULL),
        (SELECT COALESCE(SUM(all_runs.updated_at - all_runs.created_at), 0) FROM runs all_runs WHERE all_runs.conversation_id = c.id)
     FROM runs r JOIN conversations c ON c.id = r.conversation_id
     WHERE r.seq = (SELECT MAX(latest.seq) FROM runs latest WHERE latest.conversation_id = r.conversation_id)
     ORDER BY r.updated_at DESC, c.id DESC";

impl SqliteConversationRepository {
    fn read_latest_runs(&self) -> rusqlite::Result<Vec<RunOverview>> {
        let connection = self.connection.lock().unwrap();
        let mut statement = connection.prepare_cached(&LATEST_RUNS_SQL.replace("{RUN_COLUMNS}", RUN_COLUMNS))?;
        let rows = statement.query_map([], |row| {
            let run = run_from_row(row, 0)?;
            let column = |offset: usize| RUN_COLUMN_COUNT + offset;
            Ok(RunOverview {
                conversation_id: row.get(column(0))?,
                title: row.get(column(1))?,
                queue_id: row.get(column(2))?,
                activity: run.activity(),
                tokens: row.get::<_, i64>(column(3))?.max(0) as u64,
                // As datas ficam em microssegundos.
                elapsed_ms: (row.get::<_, i64>(column(4))?.max(0) / 1000) as u64,
                run,
                steps: Vec::new(),
            })
        })?;
        rows.collect()
    }

    fn read_run_steps(&self, conversation_ids: &[String]) -> rusqlite::Result<HashMap<String, Vec<RunStep>>> {
        let mut steps: HashMap<String, Vec<RunStep>> = HashMap::new();
        if conversation_ids.is_empty() {
            return Ok(steps);
        }
        let connection = self.connection.lock().unwrap();
        let placeholders = vec!["?"; conversation_ids.len()].join(", ");
        let mut statement = connection.prepare(&format!(
            "SELECT conversation_id, agent_id, run_id, step, verdict, status FROM messages
             WHERE conversation_id IN ({placeholders}) AND agent_id IS NOT NULL AND run_id IS NOT NULL
             ORDER BY conversation_id, position"
        ))?;
        let rows = statement.query_map(params_from_iter(conversation_ids), |row| {
            Ok((
                row.get::<_, String>(0)?,
                RunStep {
                    agent_id: row.get(1)?,
                    run_id: row.get(2)?,
                    step: optional_key(row, 3, StepKind::from_key)?,
                    verdict: optional_key(row, 4, Verdict::from_key)?,
                    status: parse_key(row, 5, status_from_key)?,
                },
            ))
        })?;
        for row in rows {
            let (conversation_id, step) = row?;
            steps.entry(conversation_id).or_default().push(step);
        }
        Ok(steps)
    }
}

impl ToolCallLog for SqliteConversationRepository {
    fn record(&self, activity: &ToolActivity) -> Result<(), String> {
        let arguments = serde_json::to_string(&activity.arguments)
            .map_err(|e| format!("{}: {e}", tr("argumentos da chamada ilegíveis", "unreadable call arguments")))?;
        let preview = activity.preview.as_ref();
        let now = micros(Utc::now());
        self.connection
            .lock()
            .unwrap()
            .prepare_cached(
                "INSERT INTO tool_calls (call_id, conversation_id, message_id, family, tool, access, status, arguments,
                    preview_summary, preview_content, preview_format, detail, started_at, updated_at, source)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13, ?14)
                 ON CONFLICT (call_id) DO UPDATE SET status = excluded.status, detail = excluded.detail, updated_at = excluded.updated_at",
            )
            .and_then(|mut statement| {
                statement.execute(params![
                    activity.call_id,
                    activity.conversation_id,
                    activity.message_id,
                    activity.family.key(),
                    activity.tool,
                    activity.access.key(),
                    activity.status.key(),
                    arguments,
                    preview.map(|p| p.summary.as_str()),
                    preview.and_then(|p| p.content.as_deref()),
                    preview.map(|p| p.format.key()),
                    activity.detail,
                    now,
                    activity.source,
                ])
            })
            .map(|_| ())
            .map_err(db)
    }
}

/// Chamadas de ferramenta das mensagens indicadas, na ordem em que começaram (numa consulta só para a página inteira).
fn read_tool_calls(connection: &Connection, messages: &[Message]) -> rusqlite::Result<Vec<ToolActivity>> {
    let ids: Vec<&str> = messages.iter().filter(|m| m.role == Role::Assistant).map(|m| m.id.as_str()).collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let placeholders = vec!["?"; ids.len()].join(", ");
    let sql = format!(
        "SELECT conversation_id, message_id, call_id, family, tool, access, status, arguments, preview_summary, preview_content,
            preview_format, detail, source
         FROM tool_calls WHERE message_id IN ({placeholders}) ORDER BY seq"
    );
    let mut statement = connection.prepare(&sql)?;
    let rows = statement.query_map(params_from_iter(ids), |row| {
        let arguments: String = row.get(7)?;
        let summary: Option<String> = row.get(8)?;
        let content: Option<String> = row.get(9)?;
        let format = optional_key(row, 10, PreviewFormat::from_key)?;
        Ok(ToolActivity {
            conversation_id: row.get(0)?,
            message_id: row.get(1)?,
            call_id: row.get(2)?,
            family: parse_key(row, 3, ToolFamily::from_key)?,
            source: row.get(12)?,
            tool: row.get(4)?,
            access: parse_key(row, 5, ToolAccess::from_key)?,
            status: parse_key(row, 6, ToolCallStatus::from_key)?,
            arguments: serde_json::from_str(&arguments).map_err(|e| rusqlite::Error::FromSqlConversionFailure(7, Type::Text, e.into()))?,
            preview: summary.zip(format).map(|(summary, format)| ToolPreview { summary, content, format }),
            detail: row.get(11)?,
        })
    })?;
    rows.collect()
}

impl AttachmentStore for SqliteConversationRepository {
    fn add_pending(&self, info: &AttachmentInfo, data: &[u8]) -> Result<(), String> {
        let connection = self.connection.lock().unwrap();
        connection
            .execute(
                "INSERT INTO attachments (id, name, media_type, kind, size_bytes, data, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![info.id, info.name, info.media_type, kind_key(info.kind), info.size_bytes as i64, data, micros(Utc::now())],
            )
            .map(|_| ())
            .map_err(db)
    }

    fn discard_pending(&self, id: &str) -> Result<bool, String> {
        let connection = self.connection.lock().unwrap();
        connection.execute("DELETE FROM attachments WHERE id = ?1 AND message_id IS NULL", [id]).map(|n| n > 0).map_err(db)
    }

    fn pending(&self, ids: &[String]) -> Result<Vec<AttachmentInfo>, String> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let connection = self.connection.lock().unwrap();
        let sql = format!("{ATTACHMENT_SELECT} WHERE message_id IS NULL AND id IN ({})", placeholders(ids.len()));
        let mut found: HashMap<String, AttachmentInfo> = connection
            .prepare(&sql)
            .and_then(|mut st| st.query_map(params_from_iter(ids), attachment_from_row)?.map(|r| r.map(|(_, a)| (a.id.clone(), a))).collect())
            .map_err(db)?;
        ids.iter()
            .map(|id| found.remove(id).ok_or_else(|| missing_attachment(id)))
            .collect()
    }

    fn contents(&self, ids: &[String]) -> Result<BTreeMap<String, Binary>, String> {
        if ids.is_empty() {
            return Ok(BTreeMap::new());
        }
        let connection = self.connection.lock().unwrap();
        let sql = format!("SELECT id, data FROM attachments WHERE id IN ({})", placeholders(ids.len()));
        connection
            .prepare(&sql)
            .and_then(|mut st| {
                st.query_map(params_from_iter(ids), |row| Ok((row.get::<_, String>(0)?, Binary(Arc::from(row.get::<_, Vec<u8>>(1)?)))))?
                    .collect()
            })
            .map_err(db)
    }

    fn content(&self, id: &str) -> Result<Option<(AttachmentInfo, Binary)>, String> {
        let connection = self.connection.lock().unwrap();
        connection
            .prepare_cached("SELECT message_id, id, name, media_type, size_bytes, kind, data FROM attachments WHERE id = ?1")
            .and_then(|mut st| {
                st.query_row([id], |row| {
                    let (_, info) = attachment_from_row(row)?;
                    Ok((info, Binary(Arc::from(row.get::<_, Vec<u8>>(6)?))))
                })
                .optional()
            })
            .map_err(db)
    }

    fn discard_all_pending(&self) -> Result<usize, String> {
        let connection = self.connection.lock().unwrap();
        connection.execute("DELETE FROM attachments WHERE message_id IS NULL", []).map_err(db)
    }
}

const ATTACHMENT_SELECT: &str = "SELECT message_id, id, name, media_type, size_bytes, kind FROM attachments";

fn attachment_from_row(row: &Row) -> rusqlite::Result<(Option<String>, AttachmentInfo)> {
    let size: i64 = row.get(4)?;
    Ok((
        row.get(0)?,
        AttachmentInfo {
            id: row.get(1)?,
            name: row.get(2)?,
            media_type: row.get(3)?,
            size_bytes: size.max(0) as u64,
            kind: parse_key(row, 5, kind_from_key)?,
        },
    ))
}

fn placeholders(count: usize) -> String {
    vec!["?"; count].join(", ")
}

const SUMMARY_SELECT: &str =
    "SELECT id, title, agent_id, queue_id, provider_id, model, updated_at, effort, permission_mode, context_tokens FROM conversations";
const SUMMARY_ORDER: &str = "ORDER BY updated_at DESC, id DESC";

/// Melhor mensagem de cada conversa (menor bm25) e acerto no título; título encontrado vem primeiro.
const SEARCH_SQL: &str = r#"
WITH message_matches AS (
    SELECT m.conversation_id AS conversation_id,
           bm25(messages_fts) AS rank,
           snippet(messages_fts, 0, ?2, ?3, '…', ?4) AS snippet
    FROM messages_fts JOIN messages m ON m.seq = messages_fts.rowid
    WHERE messages_fts MATCH ?1
),
best_messages AS (
    SELECT conversation_id, rank, snippet,
           ROW_NUMBER() OVER (PARTITION BY conversation_id ORDER BY rank) AS position
    FROM message_matches
),
title_matches AS (
    SELECT c.id AS conversation_id
    FROM conversations_fts JOIN conversations c ON c.seq = conversations_fts.rowid
    WHERE conversations_fts MATCH ?1
),
found AS (
    SELECT conversation_id FROM best_messages WHERE position = 1
    UNION
    SELECT conversation_id FROM title_matches
)
SELECT c.id, c.title, c.updated_at, b.snippet
FROM found f
JOIN conversations c ON c.id = f.conversation_id
LEFT JOIN best_messages b ON b.conversation_id = f.conversation_id AND b.position = 1
ORDER BY (f.conversation_id IN (SELECT conversation_id FROM title_matches)) DESC, COALESCE(b.rank, 0), c.updated_at DESC
LIMIT ?5
"#;

/// Texto do usuário vira uma consulta FTS5 segura: cada palavra entre aspas, como prefixo, todas obrigatórias.
/// Operadores e pontuação digitados não chegam ao FTS5 (nunca geram erro de sintaxe).
fn fts_query(input: &str) -> Option<String> {
    let terms: Vec<String> = input.split(|c: char| !c.is_alphanumeric()).filter(|t| !t.is_empty()).map(|t| format!("\"{t}\"*")).collect();
    (!terms.is_empty()).then(|| terms.join(" "))
}

/// Separa o trecho do FTS5 em partes, marcando os termos encontrados.
fn snippet_parts(raw: &str) -> Vec<SnippetPart> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut matched = false;
    for c in raw.chars() {
        if c == MATCH_START || c == MATCH_END {
            if !current.is_empty() {
                parts.push(SnippetPart { text: std::mem::take(&mut current), matched });
            }
            matched = c == MATCH_START;
        } else {
            current.push(c);
        }
    }
    if !current.is_empty() {
        parts.push(SnippetPart { text: current, matched });
    }
    parts
}

fn write_conversation(connection: &Connection, conversation: &Conversation) -> rusqlite::Result<()> {
    connection
        .prepare_cached(
            "INSERT INTO conversations (id, title, title_source, title_attempts, agent_id, queue_id, provider_id, model, created_at, updated_at,
                effort, permission_mode, context_tokens)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
             ON CONFLICT (id) DO UPDATE SET
                title = excluded.title, title_source = excluded.title_source, title_attempts = excluded.title_attempts,
                agent_id = excluded.agent_id, queue_id = excluded.queue_id, provider_id = excluded.provider_id,
                model = excluded.model, updated_at = excluded.updated_at, effort = excluded.effort,
                permission_mode = excluded.permission_mode, context_tokens = excluded.context_tokens",
        )?
        .execute(params![
            conversation.id,
            conversation.title,
            title_source_key(conversation.title_source),
            conversation.title_attempts,
            conversation.agent_id,
            conversation.queue_id,
            conversation.provider_id,
            conversation.model,
            micros(conversation.created_at),
            micros(conversation.updated_at),
            conversation.effort.key(),
            conversation.permission_mode.key(),
            conversation.context_tokens.map(|t| t as i64),
        ])?;
    if let Some(run) = &conversation.run {
        write_run(connection, &conversation.id, run)?;
    }
    // Só regrava a mensagem que mudou: as demais não geram escrita nem reindexação na busca.
    let mut statement = connection.prepare_cached(
        "INSERT INTO messages (id, conversation_id, position, role, content, status, provider_id, model, created_at,
            agent_id, run_id, step, verdict, context_tokens, routing)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
         ON CONFLICT (id) DO UPDATE SET content = excluded.content, status = excluded.status, position = excluded.position,
            verdict = excluded.verdict, context_tokens = excluded.context_tokens
         WHERE messages.content IS NOT excluded.content OR messages.status IS NOT excluded.status
            OR messages.position IS NOT excluded.position OR messages.verdict IS NOT excluded.verdict
            OR messages.context_tokens IS NOT excluded.context_tokens",
    )?;
    for (position, message) in conversation.messages.iter().enumerate() {
        let routing =
            message.routing.as_ref().map(serde_json::to_string).transpose().map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?;
        statement.execute(params![
            message.id,
            conversation.id,
            position as i64,
            role_key(message.role),
            message.content,
            status_key(message.status),
            message.provider_id,
            message.model,
            micros(message.created_at),
            message.agent_id,
            message.run_id,
            message.step.map(StepKind::key),
            message.verdict.map(Verdict::key),
            message.context_tokens.map(|t| t as i64),
            routing,
        ])?;
        link_attachments(connection, message)?;
    }
    Ok(())
}

fn write_run(connection: &Connection, conversation_id: &str, run: &Run) -> rusqlite::Result<()> {
    let agent_ids = serde_json::to_string(&run.agent_ids).map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?;
    let repositories = serde_json::to_string(&run.repositories).map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?;
    let previous_publication = run
        .previous_publication
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?;
    let flow = serde_json::to_string(&run.flow).map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?;
    let awaiting_step =
        run.awaiting_step.as_ref().map(serde_json::to_string).transpose().map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?;
    let scope = run.scope.as_ref().map(serde_json::to_string).transpose().map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?;
    let pending_recovery =
        run.pending_recovery.as_ref().map(serde_json::to_string).transpose().map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?;
    let orchestrator =
        run.orchestrator.as_ref().map(serde_json::to_string).transpose().map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?;
    connection
        .prepare_cached(
            "INSERT INTO runs (id, conversation_id, status, agent_ids, next_index, developer_returns, max_developer_returns,
                created_at, updated_at, repositories, kind, blocker_returns, unattended_returns, blocker_resolver_id, has_open_blocker,
                published, return_index, return_status, publishes, previous_publication, chosen_resolver_id, flow, awaiting_step,
                scope, read_only, pending_recovery, orchestrator)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25,
                ?26, ?27)
             ON CONFLICT (id) DO UPDATE SET status = excluded.status, agent_ids = excluded.agent_ids, next_index = excluded.next_index,
                developer_returns = excluded.developer_returns, updated_at = excluded.updated_at,
                repositories = excluded.repositories, blocker_returns = excluded.blocker_returns,
                has_open_blocker = excluded.has_open_blocker, published = excluded.published,
                return_index = excluded.return_index, return_status = excluded.return_status,
                chosen_resolver_id = excluded.chosen_resolver_id, awaiting_step = excluded.awaiting_step,
                pending_recovery = excluded.pending_recovery, unattended_returns = excluded.unattended_returns",
        )?
        .execute(params![
            run.id,
            conversation_id,
            run.status.key(),
            agent_ids,
            run.next_index as i64,
            run.developer_returns,
            0,
            micros(run.created_at),
            micros(run.updated_at),
            repositories,
            run.kind.key(),
            run.blocker_returns,
            run.unattended_returns,
            run.blocker_resolver_id,
            run.has_open_blocker,
            run.is_published,
            run.return_point.map(|point| point.next_index as i64),
            run.return_point.map(|point| point.status.key()),
            run.publishes,
            previous_publication,
            run.chosen_resolver_id,
            flow,
            awaiting_step,
            scope,
            run.read_only,
            pending_recovery,
            orchestrator,
        ])?;
    Ok(())
}

/// Colunas de uma execução, na ordem que `run_from_row` lê.
const RUN_COLUMNS: &str = "r.id, r.status, r.agent_ids, r.next_index, r.developer_returns, r.unattended_returns, r.created_at,
    r.updated_at, r.repositories, r.kind, r.blocker_returns, r.orchestrator, r.blocker_resolver_id, r.has_open_blocker,
    r.published, r.return_index, r.return_status, r.publishes, r.previous_publication, r.chosen_resolver_id, r.flow, r.awaiting_step,
    r.scope, r.read_only, r.pending_recovery";
/// Quantas colunas `RUN_COLUMNS` tem (as que vêm depois na consulta começam aqui).
const RUN_COLUMN_COUNT: usize = 25;

/// Execução mais recente da conversa (a que a tela mostra e que uma nova mensagem continua ou substitui).
fn read_latest_run(connection: &Connection, conversation_id: &str) -> rusqlite::Result<Option<Run>> {
    connection
        .prepare_cached(&format!("SELECT {RUN_COLUMNS} FROM runs r WHERE r.conversation_id = ?1 ORDER BY r.seq DESC LIMIT 1"))?
        .query_row([conversation_id], |row| run_from_row(row, 0))
        .optional()
}

/// Execução lida de `RUN_COLUMNS`, que começa na coluna `first` da consulta.
fn run_from_row(row: &Row, first: usize) -> rusqlite::Result<Run> {
    let column = |offset: usize| first + offset;
    let agent_ids: String = row.get(column(2))?;
    let repositories: String = row.get(column(8))?;
    let return_index: Option<i64> = row.get(column(15))?;
    let return_status = optional_key(row, column(16), RunStatus::from_key)?;
    let previous_publication: Option<String> = row.get(column(18))?;
    let flow: Option<String> = row.get(column(20))?;
    let awaiting_step: Option<String> = row.get(column(21))?;
    let scope: Option<String> = row.get(column(22))?;
    let pending_recovery: Option<String> = row.get(column(24))?;
    let orchestrator: Option<String> = row.get(column(11))?;
    Ok(Run {
        id: row.get(column(0))?,
        kind: parse_key(row, column(9), RunKind::from_key)?,
        status: parse_key(row, column(1), RunStatus::from_key)?,
        agent_ids: serde_json::from_str(&agent_ids).map_err(|e| rusqlite::Error::FromSqlConversionFailure(column(2), Type::Text, e.into()))?,
        next_index: row.get::<_, i64>(column(3))?.max(0) as usize,
        developer_returns: row.get(column(4))?,
        unattended_returns: row.get(column(5))?,
        blocker_returns: row.get(column(10))?,
        blocker_resolver_id: row.get(column(12))?,
        has_open_blocker: row.get(column(13))?,
        chosen_resolver_id: row.get(column(19))?,
        orchestrator_chose_resolver: false,
        is_published: row.get(column(14))?,
        // Para onde a execução volta depois do agente da mensagem com volta (as duas colunas vêm juntas ou nenhuma).
        return_point: return_index
            .zip(return_status)
            .map(|(next_index, status)| ReturnPoint { next_index: next_index.max(0) as usize, status }),
        publishes: row.get(column(17))?,
        previous_publication: previous_publication
            .map(|json| serde_json::from_str(&json))
            .transpose()
            .map_err(|e| rusqlite::Error::FromSqlConversionFailure(column(18), Type::Text, e.into()))?,
        repositories: serde_json::from_str(&repositories)
            .map_err(|e| rusqlite::Error::FromSqlConversionFailure(column(8), Type::Text, e.into()))?,
        // Gravada antes de guardar o fluxo: o padrão.
        flow: flow
            .map(|json| serde_json::from_str(&json))
            .transpose()
            .map_err(|e| rusqlite::Error::FromSqlConversionFailure(column(20), Type::Text, e.into()))?
            .unwrap_or_default(),
        awaiting_step: awaiting_step
            .map(|json| serde_json::from_str(&json))
            .transpose()
            .map_err(|e| rusqlite::Error::FromSqlConversionFailure(column(21), Type::Text, e.into()))?,
        scope: scope
            .map(|json| serde_json::from_str(&json))
            .transpose()
            .map_err(|e| rusqlite::Error::FromSqlConversionFailure(column(22), Type::Text, e.into()))?,
        read_only: row.get(column(23))?,
        pending_recovery: pending_recovery
            .map(|json| serde_json::from_str(&json))
            .transpose()
            .map_err(|e| rusqlite::Error::FromSqlConversionFailure(column(24), Type::Text, e.into()))?,
        orchestrator: orchestrator
            .map(|json| serde_json::from_str(&json))
            .transpose()
            .map_err(|e| rusqlite::Error::FromSqlConversionFailure(column(11), Type::Text, e.into()))?,
        created_at: timestamp(row, column(6))?,
        updated_at: timestamp(row, column(7))?,
    })
}

/// O anexo pendente passa a pertencer à mensagem. Um anexo já de outra mensagem (ou inexistente) é recusado:
/// dois envios não disputam o mesmo arquivo.
fn link_attachments(connection: &Connection, message: &Message) -> rusqlite::Result<()> {
    for (position, attachment) in message.attachments.iter().enumerate() {
        let linked = connection
            .prepare_cached("UPDATE attachments SET message_id = ?1, position = ?2 WHERE id = ?3 AND message_id IS NULL")?
            .execute(params![message.id, position as i64, attachment.id])?;
        if linked > 0 {
            continue;
        }
        let owner: Option<Option<String>> = connection
            .prepare_cached("SELECT message_id FROM attachments WHERE id = ?1")?
            .query_row([&attachment.id], |row| row.get(0))
            .optional()?;
        if owner.flatten().as_deref() != Some(message.id.as_str()) {
            return Err(rusqlite::Error::ToSqlConversionFailure(missing_attachment(&attachment.id).into()));
        }
    }
    Ok(())
}

fn read_conversation(connection: &Connection, id: &str) -> rusqlite::Result<Option<Conversation>> {
    let Some(mut conversation) = read_header(connection, id)? else { return Ok(None) };
    let (messages, _) = read_messages_before(connection, id, i64::MAX, usize::MAX)?;
    conversation.messages = messages;
    Ok(Some(conversation))
}

fn read_header(connection: &Connection, id: &str) -> rusqlite::Result<Option<Conversation>> {
    let header = connection
        .prepare_cached(
            "SELECT id, title, title_source, title_attempts, agent_id, queue_id, provider_id, model, created_at, updated_at,
                effort, permission_mode, context_tokens
             FROM conversations WHERE id = ?1",
        )?
        .query_row([id], |row| {
            Ok(Conversation {
                id: row.get(0)?,
                title: row.get(1)?,
                title_source: parse_key(row, 2, title_source_from_key)?,
                title_attempts: row.get(3)?,
                agent_id: row.get(4)?,
                queue_id: row.get(5)?,
                provider_id: row.get(6)?,
                model: row.get(7)?,
                created_at: timestamp(row, 8)?,
                updated_at: timestamp(row, 9)?,
                effort: parse_key(row, 10, Effort::from_key)?,
                permission_mode: parse_key(row, 11, PermissionMode::from_key)?,
                context_tokens: row.get::<_, Option<i64>>(12)?.map(|t| t.max(0) as u64),
                run: None,
                messages: Vec::new(),
            })
        })
        .optional()?;
    let Some(mut conversation) = header else { return Ok(None) };
    conversation.run = read_latest_run(connection, id)?;
    Ok(Some(conversation))
}

/// Até `limit` mensagens antes da posição indicada, em ordem cronológica, com os dados dos anexos
/// (numa consulta só para a página inteira). Devolve também se existem mensagens ainda mais antigas.
fn read_messages_before(connection: &Connection, conversation_id: &str, before_position: i64, limit: usize) -> rusqlite::Result<(Vec<Message>, bool)> {
    // Uma a mais que o pedido só para saber se existem mais antigas.
    let fetch = i64::try_from(limit).unwrap_or(i64::MAX).saturating_add(1);
    let mut rows: Vec<(i64, Message)> = connection
        .prepare_cached(
            "SELECT position, id, role, content, status, provider_id, model, created_at, agent_id, run_id, step, verdict, context_tokens,
                routing
             FROM messages WHERE conversation_id = ?1 AND position < ?2 ORDER BY position DESC LIMIT ?3",
        )?
        .query_map(params![conversation_id, before_position, fetch], |row| {
            Ok((
                row.get(0)?,
                Message {
                    id: row.get(1)?,
                    role: parse_key(row, 2, role_from_key)?,
                    content: row.get(3)?,
                    status: parse_key(row, 4, status_from_key)?,
                    provider_id: row.get(5)?,
                    model: row.get(6)?,
                    created_at: timestamp(row, 7)?,
                    attachments: Vec::new(),
                    agent_id: row.get(8)?,
                    run_id: row.get(9)?,
                    step: optional_key(row, 10, StepKind::from_key)?,
                    verdict: optional_key(row, 11, Verdict::from_key)?,
                    context_tokens: row.get::<_, Option<i64>>(12)?.map(|t| t.max(0) as u64),
                    routing: row
                        .get::<_, Option<String>>(13)?
                        .map(|json| serde_json::from_str(&json))
                        .transpose()
                        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(13, Type::Text, e.into()))?,
                },
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let has_older = rows.len() > limit;
    rows.truncate(limit);
    rows.reverse();
    let (Some((first, _)), Some((last, _))) = (rows.first(), rows.last()) else { return Ok((Vec::new(), has_older)) };
    let mut attachments: HashMap<String, Vec<AttachmentInfo>> = HashMap::new();
    let mut statement = connection.prepare_cached(
        "SELECT a.message_id, a.id, a.name, a.media_type, a.size_bytes, a.kind FROM attachments a
         JOIN messages m ON m.id = a.message_id
         WHERE m.conversation_id = ?1 AND m.position BETWEEN ?2 AND ?3 ORDER BY a.message_id, a.position",
    )?;
    for row in statement.query_map(params![conversation_id, first, last], attachment_from_row)? {
        let (message_id, info) = row?;
        attachments.entry(message_id.unwrap_or_default()).or_default().push(info);
    }
    let messages = rows
        .into_iter()
        .map(|(_, mut message)| {
            message.attachments = attachments.remove(&message.id).unwrap_or_default();
            message
        })
        .collect();
    Ok((messages, has_older))
}

fn summary_from_row(row: &Row) -> rusqlite::Result<ConversationSummary> {
    Ok(ConversationSummary {
        id: row.get(0)?,
        title: row.get(1)?,
        agent_id: row.get(2)?,
        queue_id: row.get(3)?,
        provider_id: row.get(4)?,
        model: row.get(5)?,
        updated_at: timestamp(row, 6)?,
        effort: parse_key(row, 7, Effort::from_key)?,
        permission_mode: parse_key(row, 8, PermissionMode::from_key)?,
        context_tokens: row.get::<_, Option<i64>>(9)?.map(|t| t.max(0) as u64),
    })
}

// Chaves gravadas no banco: as mesmas que o domínio serializa (contrato; não renomear).
fn role_key(role: Role) -> &'static str {
    match role {
        Role::User => "user",
        Role::Assistant => "assistant",
    }
}

fn role_from_key(key: &str) -> Option<Role> {
    [Role::User, Role::Assistant].into_iter().find(|r| role_key(*r) == key)
}

fn status_key(status: MessageStatus) -> &'static str {
    match status {
        MessageStatus::Streaming => "streaming",
        MessageStatus::Complete => "complete",
        MessageStatus::Cancelled => "cancelled",
        MessageStatus::Error => "error",
    }
}

const ALL_STATUSES: [MessageStatus; 4] = [MessageStatus::Streaming, MessageStatus::Complete, MessageStatus::Cancelled, MessageStatus::Error];

fn status_from_key(key: &str) -> Option<MessageStatus> {
    ALL_STATUSES.into_iter().find(|s| status_key(*s) == key)
}

fn title_source_key(source: TitleSource) -> &'static str {
    match source {
        TitleSource::Derived => "derived",
        TitleSource::Generated => "generated",
        TitleSource::Manual => "manual",
    }
}

const ALL_TITLE_SOURCES: [TitleSource; 3] = [TitleSource::Derived, TitleSource::Generated, TitleSource::Manual];

fn title_source_from_key(key: &str) -> Option<TitleSource> {
    ALL_TITLE_SOURCES.into_iter().find(|s| title_source_key(*s) == key)
}

fn kind_key(kind: AttachmentKind) -> &'static str {
    match kind {
        AttachmentKind::Image => "image",
        AttachmentKind::Pdf => "pdf",
        AttachmentKind::Text => "text",
    }
}

const ALL_KINDS: [AttachmentKind; 3] = [AttachmentKind::Image, AttachmentKind::Pdf, AttachmentKind::Text];

fn kind_from_key(key: &str) -> Option<AttachmentKind> {
    ALL_KINDS.into_iter().find(|k| kind_key(*k) == key)
}

fn parse_key<T>(row: &Row, index: usize, parse: fn(&str) -> Option<T>) -> rusqlite::Result<T> {
    let key: String = row.get(index)?;
    parse(&key).ok_or_else(|| rusqlite::Error::InvalidColumnType(index, unknown_value(&key), Type::Text))
}

/// Coluna opcional com chave do domínio: nula fica `None`; valor desconhecido é erro (banco de versão mais nova).
fn optional_key<T>(row: &Row, index: usize, parse: fn(&str) -> Option<T>) -> rusqlite::Result<Option<T>> {
    match row.get::<_, Option<String>>(index)? {
        None => Ok(None),
        Some(key) => parse(&key).map(Some).ok_or_else(|| rusqlite::Error::InvalidColumnType(index, unknown_value(&key), Type::Text)),
    }
}

fn micros(time: DateTime<Utc>) -> i64 {
    time.timestamp_micros()
}

fn timestamp(row: &Row, index: usize) -> rusqlite::Result<DateTime<Utc>> {
    let value: i64 = row.get(index)?;
    DateTime::from_timestamp_micros(value).ok_or_else(|| rusqlite::Error::IntegralValueOutOfRange(index, value))
}

fn unknown_value(key: &str) -> String {
    format!("{} '{key}'", tr("valor desconhecido", "unknown value"))
}

fn missing_attachment(id: &str) -> String {
    match locale() {
        Locale::PtBr => format!("anexo '{id}' não existe ou já foi enviado"),
        Locale::En => format!("attachment '{id}' does not exist or was already sent"),
    }
}

fn db(error: rusqlite::Error) -> String {
    format!("{}: {error}", tr("erro no histórico", "history error"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::routing::{RouteChoice, RouteKind, RouteNote};

    fn conversation_with(texts: &[&str]) -> Conversation {
        let mut conversation = Conversation::new("assistant", None, "demo", "demo-echo");
        for text in texts {
            conversation.push_message(Message::user((*text).into()));
        }
        conversation
    }

    #[test]
    fn round_trips_a_conversation_with_its_messages() {
        let repository = SqliteConversationRepository::open_in_memory();
        let mut conversation = conversation_with(&["Primeira pergunta"]);
        // A escolha automática que levou a mensagem do usuário volta com ela.
        let choice = RouteChoice::normalized(RouteKind::OnlyAgent, Some("tester".into()), None, true);
        conversation.messages[0].routing = Some(RouteNote {
            choice, reason: "só os testes".into(), manual: false,
            turns: vec![crate::domain::routing::RouteTurn {
                question: "Quem?".into(), options: vec!["Testador".into()], answer: "Testador".into(), clarification: true,
            }],
        });
        let mut reply = Message::assistant_placeholder("demo", "demo-echo");
        reply.content = "Resposta".into();
        reply.status = MessageStatus::Complete;
        conversation.push_message(reply);
        conversation.rename("Renomeada").unwrap();
        repository.save(&conversation).unwrap();

        let loaded = repository.get(&conversation.id).unwrap().unwrap();
        assert_eq!(loaded.title, "Renomeada");
        assert_eq!(loaded.title_source, TitleSource::Manual);
        assert_eq!(loaded.messages.len(), 2);
        assert_eq!((loaded.messages[1].role, loaded.messages[1].status), (Role::Assistant, MessageStatus::Complete));
        assert_eq!(loaded.messages[0].routing, conversation.messages[0].routing);
        assert!(loaded.messages[1].routing.is_none());
        assert_eq!(loaded.created_at.timestamp_micros(), conversation.created_at.timestamp_micros());
        assert!(repository.get("inexistente").unwrap().is_none());
    }

    #[test]
    fn update_changes_only_what_the_closure_touched() {
        let repository = SqliteConversationRepository::open_in_memory();
        let mut conversation = conversation_with(&["oi"]);
        conversation.rename("Teste").unwrap(); // o título provisório seria "oi" e também apareceria na busca
        repository.save(&conversation).unwrap();
        let updated = repository
            .update(&conversation.id, &mut |c| c.messages[0].content = "olá, mundo".into())
            .unwrap()
            .unwrap();
        assert_eq!(updated.messages[0].content, "olá, mundo");
        assert_eq!(repository.search("mundo", 10).unwrap().len(), 1, "o índice de busca acompanha a edição");
        assert!(repository.search("oi", 10).unwrap().is_empty());
        assert!(repository.update("inexistente", &mut |_| {}).unwrap().is_none());
    }

    #[test]
    fn lists_newest_first_in_pages() {
        let repository = SqliteConversationRepository::open_in_memory();
        let mut ids = Vec::new();
        for index in 0..5 {
            let mut conversation = conversation_with(&[&format!("conversa {index}")]);
            conversation.updated_at = DateTime::from_timestamp_micros(1_000_000 * (index + 1)).unwrap();
            repository.save(&conversation).unwrap();
            ids.push(conversation.id);
        }
        let first = repository.list(2, None).unwrap();
        assert_eq!(first.items.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), vec![ids[4].as_str(), ids[3].as_str()]);
        let second = repository.list(2, first.next_cursor.as_ref()).unwrap();
        assert_eq!(second.items[0].id, ids[2]);
        let last = repository.list(2, second.next_cursor.as_ref()).unwrap();
        assert_eq!(last.items.len(), 1);
        assert!(last.next_cursor.is_none());
    }

    #[test]
    fn search_ignores_accents_case_and_finds_prefixes_and_titles() {
        let repository = SqliteConversationRepository::open_in_memory();
        let about_history = conversation_with(&["Como guardar o HISTÓRICO das conversas no SQLite?"]);
        let mut renamed = conversation_with(&["outra coisa"]);
        renamed.rename("Integração com o GitLab").unwrap();
        repository.save(&about_history).unwrap();
        repository.save(&renamed).unwrap();

        let hits = repository.search("historico sqli", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].conversation_id, about_history.id);
        let snippet = hits[0].snippet.as_ref().unwrap();
        assert!(snippet.iter().any(|p| p.matched && p.text == "HISTÓRICO"));
        assert!(snippet.iter().any(|p| !p.matched && p.text.contains("Como guardar")));

        let by_title = repository.search("gitlab", 10).unwrap();
        assert_eq!(by_title[0].conversation_id, renamed.id);
        assert!(by_title[0].snippet.is_none(), "achou só no título");

        assert!(repository.search("  \"OR\" (*) NEAR  ", 10).is_ok(), "operadores digitados não quebram a busca");
        assert!(repository.search("", 10).unwrap().is_empty());
    }

    #[test]
    fn delete_removes_messages_and_search_entries() {
        let repository = SqliteConversationRepository::open_in_memory();
        let conversation = conversation_with(&["apagar esta conversa"]);
        repository.save(&conversation).unwrap();
        assert!(repository.delete(&conversation.id).unwrap());
        assert!(!repository.delete(&conversation.id).unwrap());
        assert!(repository.search("apagar", 10).unwrap().is_empty());
        let orphans: i64 = repository.connection.lock().unwrap().query_row("SELECT COUNT(*) FROM messages", [], |r| r.get(0)).unwrap();
        assert_eq!(orphans, 0);
    }

    #[test]
    fn a_run_keeps_its_flow_and_the_result_awaiting_approval_across_reopening() {
        use crate::domain::orchestration::{RequestReach, RequestScope, Run, RunStatus};
        use crate::domain::queue::{PlanApproval, ResultApproval};
        let repository = SqliteConversationRepository::open_in_memory();
        let mut conversation = conversation_with(&["pedido"]);
        let mut run = Run::new(vec!["developer".into(), "tester".into()]);
        run.flow.plan_approval = PlanApproval::Never;
        run.flow.step_policies.insert("developer".into(), ResultApproval::Always);
        run.wait_for_step_approval("developer", "m1");
        run.scope = Some(RequestScope { agent_id: "tester".into(), reach: RequestReach::UpToAgent, follow_to_end: false });
        run.read_only = true;
        conversation.run = Some(run.clone());
        repository.save(&conversation).unwrap();
        // Esperar o usuário sobrevive a fechar o app: só a execução em andamento vira cancelada.
        repository.close_interrupted_replies().unwrap();

        let loaded = repository.get(&conversation.id).unwrap().unwrap().run.unwrap();
        assert_eq!((loaded.status, loaded.awaiting_step.clone(), loaded.flow.clone()), (RunStatus::AwaitingStepApproval, run.awaiting_step, run.flow));
        assert_eq!((loaded.scope.clone(), loaded.read_only), (run.scope.clone(), true), "o escopo do pedido também fica");

        let mut approved = loaded;
        approved.approve_step("m1").unwrap();
        conversation.run = Some(approved);
        repository.save(&conversation).unwrap();
        let loaded = repository.get(&conversation.id).unwrap().unwrap().run.unwrap();
        assert_eq!((loaded.status, loaded.awaiting_step, loaded.next_index), (RunStatus::Running, None, 1));
    }

    #[test]
    fn the_problem_awaiting_the_user_and_the_orchestrator_llm_survive_reopening() {
        use crate::domain::effort::Effort;
        use crate::domain::orchestration::{Run, RunStatus};
        use crate::domain::recovery::{ModelChoice, OrchestratorLlm, PendingRecovery, RecoverySuggestion, Trouble};
        let repository = SqliteConversationRepository::open_in_memory();
        let mut conversation = conversation_with(&["pedido"]);
        let mut run = Run::new(vec!["planner".into(), "developer".into(), "reviewer".into()]);
        run.orchestrator =
            Some(OrchestratorLlm { model: Some(ModelChoice { provider_id: "demo".into(), model: "demo-echo".into() }), effort: Some(Effort::low()) });
        run.next_index = 2;
        let pending = PendingRecovery {
            trouble: Trouble::Rejected,
            agent_id: "reviewer".into(),
            message_id: "m2".into(),
            suggestion: Some(RecoverySuggestion { agent_id: "planner".into(), reason: "a arquitetura mudou".into() }),
            reason: "a arquitetura mudou".into(),
            candidate_ids: vec!["planner".into(), "developer".into()],
            fallback_agent_id: Some("developer".into()),
        };
        run.wait_for_recovery(pending.clone());
        conversation.run = Some(run.clone());
        repository.save(&conversation).unwrap();
        repository.close_interrupted_replies().unwrap();

        let mut loaded = repository.get(&conversation.id).unwrap().unwrap().run.unwrap();
        assert_eq!((loaded.status, loaded.pending_recovery.clone()), (RunStatus::AwaitingRecovery, Some(pending.clone())));
        assert_eq!(loaded.orchestrator, run.orchestrator);

        assert_eq!(loaded.take_pending_recovery(), Ok(pending));
        loaded.send_back_to(0);
        conversation.run = Some(loaded);
        repository.save(&conversation).unwrap();
        let loaded = repository.get(&conversation.id).unwrap().unwrap().run.unwrap();
        assert_eq!((loaded.status, loaded.pending_recovery, loaded.next_index), (RunStatus::Running, None, 0));
        assert_eq!((loaded.developer_returns, loaded.unattended_returns), (1, 1));
    }

    #[test]
    fn interrupted_replies_become_cancelled() {
        let repository = SqliteConversationRepository::open_in_memory();
        let mut conversation = conversation_with(&["pergunta"]);
        conversation.push_message(Message::assistant_placeholder("demo", "demo-echo"));
        repository.save(&conversation).unwrap();
        assert_eq!(repository.close_interrupted_replies().unwrap(), 1);
        let loaded = repository.get(&conversation.id).unwrap().unwrap();
        assert_eq!(loaded.messages[1].status, MessageStatus::Cancelled);
    }

    fn tool_call(conversation: &Conversation, message_id: &str, call_id: &str, status: ToolCallStatus) -> ToolActivity {
        ToolActivity {
            conversation_id: conversation.id.clone(),
            message_id: message_id.into(),
            call_id: call_id.into(),
            family: ToolFamily::Terminal,
            source: None,
            tool: "Bash".into(),
            access: ToolAccess::Command,
            status,
            arguments: serde_json::json!({ "command": "npm test" }),
            preview: Some(ToolPreview { summary: "npm test".into(), content: Some("npm test".into()), format: PreviewFormat::Command }),
            detail: None,
        }
    }

    /// Conversa com uma pergunta e a resposta do agente gravadas; devolve o id da resposta.
    fn saved_reply(repository: &SqliteConversationRepository) -> (Conversation, String) {
        let mut conversation = conversation_with(&["pergunta"]);
        let reply = Message::assistant_placeholder("demo", "demo-echo");
        let reply_id = reply.id.clone();
        conversation.push_message(reply);
        repository.save(&conversation).unwrap();
        (conversation, reply_id)
    }

    #[test]
    fn tool_calls_come_back_with_their_reply_in_the_order_they_started() {
        let repository = SqliteConversationRepository::open_in_memory();
        let (conversation, reply_id) = saved_reply(&repository);
        repository.record(&tool_call(&conversation, &reply_id, "a", ToolCallStatus::AwaitingApproval)).unwrap();
        let mut search = tool_call(&conversation, &reply_id, "b", ToolCallStatus::Running);
        search.preview = None;
        search.family = ToolFamily::Mcp;
        search.source = Some("Banco de dados".into());
        repository.record(&search).unwrap();
        // O passo seguinte da primeira substitui o anterior sem mudar a ordem.
        let mut denied = tool_call(&conversation, &reply_id, "a", ToolCallStatus::Denied);
        denied.detail = Some("Negada pelo usuário.".into());
        repository.record(&denied).unwrap();

        let view = repository.get_recent(&conversation.id, 40).unwrap().unwrap();
        assert_eq!(view.tool_calls.iter().map(|c| c.call_id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(view.tool_calls[0], denied);
        assert_eq!(view.tool_calls[1], search);
        let page = repository.messages_before(&conversation.id, &reply_id, 40).unwrap();
        assert!(page.tool_calls.is_empty(), "a página anterior à resposta não traz as chamadas dela");
    }

    #[test]
    fn open_tool_calls_close_with_the_interrupted_replies_and_leave_with_the_conversation() {
        let repository = SqliteConversationRepository::open_in_memory();
        let (conversation, reply_id) = saved_reply(&repository);
        repository.record(&tool_call(&conversation, &reply_id, "esperando", ToolCallStatus::AwaitingApproval)).unwrap();
        repository.record(&tool_call(&conversation, &reply_id, "rodando", ToolCallStatus::Running)).unwrap();
        repository.record(&tool_call(&conversation, &reply_id, "feita", ToolCallStatus::Done)).unwrap();
        repository.close_interrupted_replies().unwrap();

        let calls = repository.get_recent(&conversation.id, 40).unwrap().unwrap().tool_calls;
        let steps: Vec<(ToolCallStatus, Option<&str>)> = calls.iter().map(|c| (c.status, c.detail.as_deref())).collect();
        assert_eq!(
            steps,
            [(ToolCallStatus::Denied, Some(interrupted_approval())), (ToolCallStatus::Failed, Some(interrupted_call())), (ToolCallStatus::Done, None)]
        );
        repository.delete(&conversation.id).unwrap();
        let remaining: i64 = repository.connection.lock().unwrap().query_row("SELECT COUNT(*) FROM tool_calls", [], |r| r.get(0)).unwrap();
        assert_eq!(remaining, 0);
    }

    #[test]
    fn tool_call_keys_match_the_domain_serialization() {
        for status in ToolCallStatus::ALL {
            assert_eq!(serde_json::to_value(status).unwrap(), status.key());
        }
        for family in ToolFamily::ALL {
            assert_eq!(serde_json::to_value(family).unwrap(), family.key());
        }
        for access in ToolAccess::ALL {
            assert_eq!(serde_json::to_value(access).unwrap(), access.key());
        }
        for format in PreviewFormat::ALL {
            assert_eq!(serde_json::to_value(format).unwrap(), format.key());
        }
    }

    #[test]
    fn keys_match_the_domain_serialization() {
        for status in ALL_STATUSES {
            assert_eq!(serde_json::to_value(status).unwrap(), status_key(status));
        }
        for source in ALL_TITLE_SOURCES {
            assert_eq!(serde_json::to_value(source).unwrap(), title_source_key(source));
        }
        for role in [Role::User, Role::Assistant] {
            assert_eq!(serde_json::to_value(role).unwrap(), role_key(role));
        }
    }

    #[test]
    fn reopening_keeps_data_and_does_not_rerun_migrations() {
        let path = std::env::temp_dir().join(format!("orquestra-db-{}", uuid::Uuid::new_v4())).join("orquestra.db");
        let conversation = conversation_with(&["persistente"]);
        SqliteConversationRepository::open(&path).unwrap().save(&conversation).unwrap();
        let reopened = SqliteConversationRepository::open(&path).unwrap();
        assert_eq!(reopened.get(&conversation.id).unwrap().unwrap().messages[0].content, "persistente");
        drop(reopened);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn attachments_belong_to_their_message_and_leave_with_the_conversation() {
        let repository = SqliteConversationRepository::open_in_memory();
        let info = AttachmentInfo { id: "a1".into(), name: "nota.txt".into(), media_type: "text/plain".into(), size_bytes: 3, kind: AttachmentKind::Text };
        let left_behind = AttachmentInfo { id: "a2".into(), ..info.clone() };
        repository.add_pending(&info, b"abc").unwrap();
        repository.add_pending(&left_behind, b"xyz").unwrap();
        assert!(repository.pending(&["a1".into(), "nao".into()]).is_err());

        let mut conversation = conversation_with(&[]);
        conversation.push_message(Message::user("veja".into()).with_attachments(vec![info.clone()]));
        repository.save(&conversation).unwrap();
        repository.save(&conversation).unwrap(); // regravar não perde o vínculo
        assert!(repository.pending(&["a1".into()]).is_err(), "enviado deixa de ser pendente");
        assert!(!repository.discard_pending("a1").unwrap());
        assert_eq!(repository.get(&conversation.id).unwrap().unwrap().messages[0].attachments, vec![info.clone()]);
        assert_eq!(&*repository.contents(&["a1".into()]).unwrap()["a1"].0, b"abc");

        let mut other = conversation_with(&[]);
        other.push_message(Message::user("roubar".into()).with_attachments(vec![info]));
        assert!(repository.save(&other).is_err(), "anexo de outra mensagem é recusado");

        assert_eq!(repository.discard_all_pending().unwrap(), 1);
        repository.delete(&conversation.id).unwrap();
        let remaining: i64 = repository.connection.lock().unwrap().query_row("SELECT COUNT(*) FROM attachments", [], |r| r.get(0)).unwrap();
        assert_eq!(remaining, 0);
    }
}
