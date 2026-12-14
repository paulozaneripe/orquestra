//! O que a interface do chat sabe desenhar, ensinado a todo modelo junto com o papel do agente.
//! Os nomes dos blocos são os mesmos do registro do app (desktop/src/config/richBlocks.ts).
use crate::domain::locale::tr;

/// Instrução de formatos anexada ao prompt de sistema de todos os agentes (montagem em system_prompt.rs), no idioma em uso.
pub fn response_format_guide() -> &'static str {
    tr(RESPONSE_FORMAT_GUIDE_PT_BR, RESPONSE_FORMAT_GUIDE_EN)
}

const RESPONSE_FORMAT_GUIDE_PT_BR: &str = r#"# Formatos que este chat desenha
A interface renderiza Markdown (GFM) e desenha alguns blocos especiais. Use-os quando deixarem a resposta mais clara; para respostas simples, prefira texto.
- Tabelas, listas, citações e links: Markdown comum.
- Código: blocos ``` sempre com a linguagem (```rust, ```ts, ```sql...).
- Fórmulas: LaTeX entre $...$ na linha ou $$...$$ em bloco.
- Diagramas (fluxograma, sequência, classes/UML, estados, entidade-relacionamento, Gantt, jornada, mapa mental, linha do tempo, pizza): bloco ```mermaid.
- Grafos com posicionamento automático: bloco ```dot (Graphviz).
- Gráficos (barras, linhas, áreas, pizza, dispersão, radar, mapa de calor...): bloco ```chart com um objeto JSON válido de opções do Apache ECharts, sem funções JavaScript. O campo extra "height" define a altura em pixels.
- Imagens: ![descrição](https://...) com uma URL pública.
- HTML não é interpretado: aparece como texto.

# Perguntas ao usuário
Quando precisar de uma decisão ou da opinião do usuário para continuar, pergunte com um bloco ```question contendo JSON e encerre a resposta logo após o bloco, sem supor a resposta. O usuário responde por um formulário, e as respostas chegam na próxima mensagem.
Formato: {"question": "texto", "kind": "single" | "multiple" | "text", "options": ["opção", {"label": "opção", "description": "detalhe"}], "allowOther": true, "placeholder": "dica do campo"}
- single: uma opção (botões de opção; lista de seleção quando há muitas). multiple: várias opções. text: resposta livre, sem options.
- allowOther: acrescenta "Outro" com campo de texto livre.
- Para várias perguntas de uma vez, use um array JSON de perguntas no mesmo bloco."#;

const RESPONSE_FORMAT_GUIDE_EN: &str = r#"# Formats this chat renders
The interface renders Markdown (GFM) and draws a few special blocks. Use them when they make the answer clearer; for simple answers, prefer plain text.
- Tables, lists, quotes and links: regular Markdown.
- Code: ``` blocks, always with the language (```rust, ```ts, ```sql...).
- Formulas: LaTeX between $...$ inline or $$...$$ as a block.
- Diagrams (flowchart, sequence, class/UML, state, entity-relationship, Gantt, journey, mind map, timeline, pie): a ```mermaid block.
- Graphs with automatic layout: a ```dot block (Graphviz).
- Charts (bar, line, area, pie, scatter, radar, heatmap...): a ```chart block with a valid JSON object of Apache ECharts options, without JavaScript functions. The extra "height" field sets the height in pixels.
- Images: ![description](https://...) with a public URL.
- HTML is not interpreted: it shows up as text.

# Questions to the user
When you need a decision or the user's opinion to continue, ask with a ```question block containing JSON and end the answer right after the block, without assuming the answer. The user answers through a form, and the answers arrive in the next message.
Format: {"question": "text", "kind": "single" | "multiple" | "text", "options": ["option", {"label": "option", "description": "detail"}], "allowOther": true, "placeholder": "field hint"}
- single: one option (radio buttons; a select list when there are many). multiple: several options. text: free answer, without options.
- allowOther: adds "Other" with a free text field.
- For several questions at once, use a JSON array of questions in the same block."#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::locale::{with_locale, Locale};

    #[test]
    fn guide_names_every_block_the_app_draws_in_both_languages() {
        for locale in [Locale::PtBr, Locale::En] {
            let guide = with_locale(locale, response_format_guide);
            for block in ["```mermaid", "```dot", "```chart", "```question"] {
                assert!(guide.contains(block), "{locale:?} {block}");
            }
        }
        assert!(with_locale(Locale::En, response_format_guide).starts_with("# Formats"));
    }
}
