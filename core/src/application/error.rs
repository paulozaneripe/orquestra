use std::fmt;

use crate::domain::locale::tr;

/// Erros de aplicação. `code()` é o código JSON-RPC exposto: contrato, não renumerar. A mensagem sai no idioma em uso.
#[derive(Debug)]
pub enum AppError {
    InvalidParams(String),
    NotFound(String),
    ProviderUnavailable(String),
    Internal(String),
    /// A credencial ou conexão foi recusada pelo serviço (mensagem pronta para o usuário).
    VerificationFailed(String),
    /// Etapa anterior do passo a passo ainda não foi concluída.
    SetupStepPending(String),
    /// Regra de negócio de agentes e filas (mensagem pronta para o usuário).
    RuleViolated(String),
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AppError::InvalidParams(detail) => write!(f, "{}: {detail}", tr("Parâmetros inválidos", "Invalid parameters")),
            AppError::NotFound(detail) => write!(f, "{}: {detail}", tr("Não encontrado", "Not found")),
            AppError::ProviderUnavailable(detail) => write!(f, "{}: {detail}", tr("Provedor indisponível", "Provider unavailable")),
            AppError::Internal(detail) => write!(f, "{}: {detail}", tr("Erro interno", "Internal error")),
            AppError::VerificationFailed(message) | AppError::SetupStepPending(message) | AppError::RuleViolated(message) => {
                f.write_str(message)
            }
        }
    }
}

impl std::error::Error for AppError {}

impl AppError {
    pub fn code(&self) -> i64 {
        match self {
            AppError::InvalidParams(_) => -32602,
            AppError::NotFound(_) => -32004,
            AppError::ProviderUnavailable(_) => -32010,
            AppError::Internal(_) => -32603,
            AppError::VerificationFailed(_) => -32020,
            AppError::SetupStepPending(_) => -32021,
            AppError::RuleViolated(_) => -32022,
        }
    }
}
