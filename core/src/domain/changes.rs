//! Aba Alterações: o que a execução mudou em cada repositório, arquivo por arquivo, a partir do diff do git. As chaves
//! serializadas são contrato com a interface: não renomear.
use serde::{Deserialize, Serialize};

/// Patch de um arquivo além disto chega cortado: a aba é para revisar, não para abrir arquivos gerados enormes.
pub const MAX_PATCH_CHARS: usize = 200_000;
/// Arquivo novo (ainda fora do git) maior que isto entra só com o nome e o tamanho, sem o conteúdo.
pub const MAX_UNTRACKED_BYTES: u64 = 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FileChangeKind {
    Added,
    Modified,
    Deleted,
    Renamed,
}

/// Um arquivo alterado: o tipo da mudança, as linhas somadas e tiradas e o patch (só os trechos `@@`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangedFile {
    pub path: String,
    /// Caminho anterior, quando o arquivo foi renomeado.
    pub old_path: Option<String>,
    pub kind: FileChangeKind,
    pub additions: u32,
    pub deletions: u32,
    pub binary: bool,
    /// Ainda sem commit na cópia isolada.
    pub uncommitted: bool,
    pub patch: String,
    /// O patch passou de `MAX_PATCH_CHARS` (ou o arquivo novo de `MAX_UNTRACKED_BYTES`) e chegou cortado.
    pub truncated: bool,
}

impl ChangedFile {
    fn new(path: String, kind: FileChangeKind) -> Self {
        Self { path, old_path: None, kind, additions: 0, deletions: 0, binary: false, uncommitted: false, patch: String::new(), truncated: false }
    }
}

/// De onde saíram as alterações de um repositório.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ChangesSource {
    /// Da cópia isolada: o que foi commitado na branch e o que ainda não foi.
    WorkCopy,
    /// Da branch no repositório local (a cópia já saiu): só o que foi commitado.
    Branch,
    /// Da branch no repositório local enquanto a cópia da execução não abre (plano por aprovar): só o que foi commitado.
    BranchBeforeCopy,
    /// Sem cópia e sem a branch no repositório local.
    Unavailable,
}

/// Um commit da branch da tarefa (desde onde ela saiu da base), para escolher o intervalo do diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchCommit {
    pub hash: String,
    pub short_hash: String,
    pub subject: String,
    pub author: String,
    /// ISO 8601.
    pub committed_at: String,
}

/// Separador de campos e de registros do `git log` em `COMMIT_LOG_FORMAT` (não aparecem em mensagens de commit).
const FIELD_SEPARATOR: char = '\u{1f}';
const RECORD_SEPARATOR: char = '\u{1e}';
/// Formato do `git log` que `parse_commit_log` lê: hash, hash curto, assunto, autor e data, nessa ordem.
pub const COMMIT_LOG_FORMAT: &str = "--format=%H%x1f%h%x1f%s%x1f%an%x1f%cI%x1e";

/// Commits do `git log` com `COMMIT_LOG_FORMAT`, na ordem em que vieram (do mais novo ao mais antigo).
pub fn parse_commit_log(log: &str) -> Vec<BranchCommit> {
    log.split(RECORD_SEPARATOR)
        .filter_map(|record| {
            let mut fields = record.trim_start_matches(['\n', '\r']).split(FIELD_SEPARATOR);
            let mut next = || fields.next().map(str::to_string);
            let commit = BranchCommit { hash: next()?, short_hash: next()?, subject: next()?, author: next()?, committed_at: next()?.trim().to_string() };
            is_commit_hash(&commit.hash).then_some(commit)
        })
        .collect()
}

fn is_commit_hash(text: &str) -> bool {
    text.len() >= 7 && text.chars().all(|c| c.is_ascii_hexdigit())
}

/// Intervalo do diff pedido pela tela, por hash completo. `from` vazio: de onde a branch saiu da base; `to` vazio: até a
/// versão atual (a cópia como está, ou a ponta da branch sem a cópia). As chaves são contrato com a interface.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangesRange {
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub to: Option<String>,
}

impl ChangesRange {
    /// O intervalo, se valer para os commits da branch (do mais novo ao mais antigo): cada lado é um desses commits (ou
    /// o padrão) e o "de" vem antes do "até". Senão (ex.: a branch foi reescrita), o padrão: base até a versão atual.
    pub fn checked_against(&self, commits: &[BranchCommit]) -> ChangesRange {
        let position = |hash: &Option<String>| match hash {
            None => Some(None),
            Some(hash) => commits.iter().position(|commit| commit.hash == *hash).map(Some),
        };
        let (Some(from), Some(to)) = (position(&self.from), position(&self.to)) else { return ChangesRange::default() };
        // Na lista, o mais novo vem primeiro: a base fica depois do último commit; a versão atual, antes do primeiro.
        let from_order = from.unwrap_or(commits.len()) as isize;
        let to_order = to.map_or(-1, |index| index as isize);
        if to_order < from_order {
            self.clone()
        } else {
            ChangesRange::default()
        }
    }
}

/// Alterações de um repositório da execução, comparadas com a branch base.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryChanges {
    pub project: String,
    pub branch: String,
    pub base_branch: Option<String>,
    pub source: ChangesSource,
    pub files: Vec<ChangedFile>,
    /// Por que as alterações não vieram (sem cópia, git falhou...).
    pub error: Option<String>,
    /// Commits da branch desde a base, do mais novo ao mais antigo.
    pub commits: Vec<BranchCommit>,
    /// Intervalo que o diff mostra (o pedido, se valeu; senão o padrão).
    pub range: ChangesRange,
}

/// Separa a saída do `git diff` (com `core.quotepath=false`) em arquivos. Cada trecho começa em `diff --git`; o patch
/// guardado é só a parte dos `@@`, que é o que a tela desenha.
pub fn parse_unified_diff(diff: &str) -> Vec<ChangedFile> {
    let mut files = Vec::new();
    let mut section: Vec<&str> = Vec::new();
    for line in diff.lines() {
        if line.starts_with("diff --git ") && !section.is_empty() {
            files.extend(parse_file_section(&section));
            section.clear();
        }
        section.push(line);
    }
    if !section.is_empty() {
        files.extend(parse_file_section(&section));
    }
    files
}

fn parse_file_section(lines: &[&str]) -> Option<ChangedFile> {
    let header = lines.first()?.strip_prefix("diff --git ")?;
    let mut kind = FileChangeKind::Modified;
    let (mut old_path, mut new_path) = (None, None);
    let mut binary = false;
    let mut hunks_start = None;
    for (index, line) in lines.iter().enumerate().skip(1) {
        if line.starts_with("@@") {
            hunks_start = Some(index);
            break;
        }
        if line.starts_with("new file mode") {
            kind = FileChangeKind::Added;
        } else if line.starts_with("deleted file mode") {
            kind = FileChangeKind::Deleted;
        } else if let Some(path) = line.strip_prefix("rename from ") {
            kind = FileChangeKind::Renamed;
            old_path = Some(unquote(path));
        } else if let Some(path) = line.strip_prefix("rename to ") {
            new_path = Some(unquote(path));
        } else if let Some(path) = line.strip_prefix("--- a/") {
            old_path.get_or_insert_with(|| unquote(path));
        } else if let Some(path) = line.strip_prefix("+++ b/") {
            new_path = Some(unquote(path));
        } else if line.starts_with("Binary files ") || line.starts_with("GIT binary patch") {
            binary = true;
        }
    }
    let path = new_path.clone().or_else(|| old_path.clone()).or_else(|| path_of_header(header))?;
    let mut file = ChangedFile::new(path, kind);
    file.binary = binary;
    if kind == FileChangeKind::Renamed {
        file.old_path = old_path;
    }
    if let Some(start) = hunks_start {
        let hunks = &lines[start..];
        for line in hunks {
            match line.as_bytes().first() {
                Some(b'+') => file.additions += 1,
                Some(b'-') => file.deletions += 1,
                _ => {}
            }
        }
        set_patch(&mut file, hunks.join("\n"));
    }
    Some(file)
}

/// Caminho de um `diff --git a/x b/x` sem as linhas `---`/`+++` (binário ou só modo): as duas metades são iguais.
fn path_of_header(header: &str) -> Option<String> {
    let rest = header.strip_prefix("a/")?;
    let middle = rest.len().checked_sub(2)? / 2;
    let (old, new) = (rest.get(..middle)?, rest.get(middle..)?);
    (new.strip_prefix(" b/") == Some(old)).then(|| old.to_string())
}

/// O git põe entre aspas os caminhos com caracteres especiais (`"a/dir/com \"aspas\".txt"`).
fn unquote(path: &str) -> String {
    let path = path.trim_end_matches('\t');
    match path.strip_prefix('"').and_then(|p| p.strip_suffix('"')) {
        Some(quoted) => quoted.replace("\\\"", "\"").replace("\\\\", "\\"),
        None => path.to_string(),
    }
}

fn set_patch(file: &mut ChangedFile, patch: String) {
    if patch.len() > MAX_PATCH_CHARS {
        let mut end = MAX_PATCH_CHARS;
        while !patch.is_char_boundary(end) {
            end -= 1;
        }
        let cut = patch[..end].rfind('\n').unwrap_or(end);
        file.patch = patch[..cut].to_string();
        file.truncated = true;
    } else {
        file.patch = patch;
    }
}

/// Arquivo novo que ainda não entrou no git: o patch é o conteúdo inteiro como linhas somadas. `None` no conteúdo = maior
/// que `MAX_UNTRACKED_BYTES` (entra sem patch).
pub fn untracked_file(path: String, content: Option<&[u8]>) -> ChangedFile {
    let mut file = ChangedFile::new(path, FileChangeKind::Added);
    file.uncommitted = true;
    let Some(content) = content else {
        file.truncated = true;
        return file;
    };
    if content.contains(&0) {
        file.binary = true;
        return file;
    }
    let text = String::from_utf8_lossy(content);
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        return file;
    }
    file.additions = lines.len() as u32;
    let body: Vec<String> = lines.iter().map(|line| format!("+{line}")).collect();
    set_patch(&mut file, format!("@@ -0,0 +1,{} @@\n{}", lines.len(), body.join("\n")));
    file
}

/// Caminhos com alteração sem commit, da saída de `git status --porcelain=v1 -z --untracked-files=all`. Numa renomeação o
/// git escreve o caminho novo e, na entrada seguinte, o antigo (que não conta).
pub fn uncommitted_paths(status: &str) -> Vec<String> {
    let mut paths = Vec::new();
    let mut entries = status.split('\0').filter(|entry| !entry.is_empty());
    while let Some(entry) = entries.next() {
        let Some(path) = entry.get(3..) else { continue };
        paths.push(path.to_string());
        if entry.starts_with('R') || entry.starts_with('C') {
            entries.next();
        }
    }
    paths
}

/// Arquivos ainda fora do git, da mesma saída do `git status` (entradas `??`).
pub fn untracked_paths(status: &str) -> Vec<String> {
    status.split('\0').filter_map(|entry| entry.strip_prefix("?? ")).map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    fn commit(hash: &str) -> BranchCommit {
        BranchCommit { hash: hash.into(), short_hash: hash[..7].into(), subject: "x".into(), author: "a".into(), committed_at: "2026-12-12".into() }
    }

    #[test]
    fn the_commit_log_is_read_field_by_field() {
        let log = "aaaaaaa1111\u{1f}aaaaaaa\u{1f}Registrar no CHANGELOG\u{1f}Ana\u{1f}2026-12-12T10:00:00-03:00\u{1e}\n\
                   bbbbbbb2222\u{1f}bbbbbbb\u{1f}Assunto com | e ; \u{1f}Bia\u{1f}2026-12-11T09:00:00-03:00\u{1e}\n";
        let commits = parse_commit_log(log);
        assert_eq!(commits.len(), 2);
        assert_eq!((commits[0].short_hash.as_str(), commits[0].subject.as_str()), ("aaaaaaa", "Registrar no CHANGELOG"));
        assert_eq!((commits[1].author.as_str(), commits[1].committed_at.as_str()), ("Bia", "2026-12-11T09:00:00-03:00"));
        assert!(parse_commit_log("").is_empty());
    }

    #[test]
    fn a_range_holds_only_for_commits_of_the_branch_in_order() {
        // Do mais novo ao mais antigo.
        let commits = [commit("ccccccc3"), commit("bbbbbbb2"), commit("aaaaaaa1")];
        let range = |from: Option<&str>, to: Option<&str>| ChangesRange { from: from.map(str::to_string), to: to.map(str::to_string) };
        let whole = ChangesRange::default();
        assert_eq!(range(Some("aaaaaaa1"), Some("bbbbbbb2")).checked_against(&commits), range(Some("aaaaaaa1"), Some("bbbbbbb2")), "só o commit b");
        assert_eq!(range(None, Some("aaaaaaa1")).checked_against(&commits), range(None, Some("aaaaaaa1")), "da base até o primeiro");
        assert_eq!(range(Some("ccccccc3"), None).checked_against(&commits), range(Some("ccccccc3"), None), "do último até a versão atual");
        assert_eq!(range(Some("bbbbbbb2"), Some("aaaaaaa1")).checked_against(&commits), whole, "o de depois do até");
        assert_eq!(range(Some("bbbbbbb2"), Some("bbbbbbb2")).checked_against(&commits), whole, "intervalo vazio");
        assert_eq!(range(Some("ddddddd4"), None).checked_against(&commits), whole, "commit de fora da branch");
        assert_eq!(range(Some("--output=x"), None).checked_against(&commits), whole);
    }

    use super::*;

    const DIFF: &str = r"diff --git a/src/cpf.ts b/src/cpf.ts
index 1111111..2222222 100644
--- a/src/cpf.ts
+++ b/src/cpf.ts
@@ -1,3 +1,4 @@
 export function validarCpf(v: string) {
-  return v.length === 11;
+  const digitos = v.replace(/\D/g, '');
+  return digitos.length === 11;
 }
diff --git a/src/novo arquivo.ts b/src/novo arquivo.ts
new file mode 100644
index 0000000..3333333
--- /dev/null
+++ b/src/novo arquivo.ts
@@ -0,0 +1 @@
+export const x = 1;
diff --git a/old.ts b/old.ts
deleted file mode 100644
--- a/old.ts
+++ /dev/null
@@ -1 +0,0 @@
-antigo
diff --git a/a.ts b/b.ts
similarity index 100%
rename from a.ts
rename to b.ts
diff --git a/logo.png b/logo.png
index 4444444..5555555 100644
Binary files a/logo.png and b/logo.png differ
";

    #[test]
    fn splits_the_diff_into_files_with_kind_counts_and_patch() {
        let files = parse_unified_diff(DIFF);
        let summary: Vec<(&str, FileChangeKind, u32, u32, bool)> =
            files.iter().map(|f| (f.path.as_str(), f.kind, f.additions, f.deletions, f.binary)).collect();
        assert_eq!(
            summary,
            vec![
                ("src/cpf.ts", FileChangeKind::Modified, 2, 1, false),
                ("src/novo arquivo.ts", FileChangeKind::Added, 1, 0, false),
                ("old.ts", FileChangeKind::Deleted, 0, 1, false),
                ("b.ts", FileChangeKind::Renamed, 0, 0, false),
                ("logo.png", FileChangeKind::Modified, 0, 0, true),
            ]
        );
        assert!(files[0].patch.starts_with("@@ -1,3 +1,4 @@\n export function"), "só os trechos, sem o cabeçalho");
        assert_eq!(files[3].old_path.as_deref(), Some("a.ts"));
        assert_eq!(files[0].old_path, None, "só a renomeação guarda o caminho antigo");
    }

    #[test]
    fn a_huge_patch_is_cut_on_a_line_boundary() {
        let body: String = (0..30_000).map(|i| format!("+linha {i}\n")).collect();
        let diff = format!("diff --git a/g.txt b/g.txt\n--- a/g.txt\n+++ b/g.txt\n@@ -0,0 +1,30000 @@\n{body}");
        let file = &parse_unified_diff(&diff)[0];
        assert!(file.truncated && file.patch.len() <= MAX_PATCH_CHARS && file.patch.ends_with(|c: char| c.is_ascii_digit()));
        assert_eq!(file.additions, 30_000, "a contagem é do arquivo inteiro");
    }

    #[test]
    fn untracked_files_become_additions_and_status_tells_what_is_uncommitted() {
        let file = untracked_file("n.ts".into(), Some(b"a\nb\n"));
        assert_eq!((file.kind, file.additions, file.uncommitted, file.patch.as_str()), (FileChangeKind::Added, 2, true, "@@ -0,0 +1,2 @@\n+a\n+b"));
        assert!(untracked_file("i.png".into(), Some(&[0x89, 0, 1])).binary);
        assert!(untracked_file("big.bin".into(), None).truncated);

        let status = " M src/cpf.ts\0R  b.ts\0a.ts\0?? n.ts\0";
        assert_eq!(uncommitted_paths(status), vec!["src/cpf.ts", "b.ts", "n.ts"]);
        assert_eq!(untracked_paths(status), vec!["n.ts"]);
    }
}
