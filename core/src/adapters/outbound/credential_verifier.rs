//! Valida os tokens das integrações com uma chamada de leitura em cada serviço (nada é criado ou alterado).
//! TLS nativo do Windows: respeita os certificados corporativos instalados na máquina.
use std::time::Duration;

use async_trait::async_trait;
use reqwest::{Client, RequestBuilder, StatusCode};
use serde::Deserialize;

use crate::application::ports::CredentialVerifier;
use crate::domain::locale::{locale, Locale};
use crate::domain::setup::{github_api_url, IntegrationKind};

const TIMEOUT: Duration = Duration::from_secs(15);

pub struct HttpCredentialVerifier {
    client: Client,
}

impl HttpCredentialVerifier {
    pub fn new() -> Self {
        let client = Client::builder()
            .timeout(TIMEOUT)
            .user_agent(concat!("Orquestra/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("cliente HTTP");
        Self { client }
    }
}

#[derive(Deserialize)]
struct GitlabUser {
    username: String,
}

/// Usuário do GitHub (`/user`): o login.
#[derive(Deserialize)]
struct GithubUser {
    login: String,
}

#[derive(Deserialize)]
struct YoutrackUser {
    login: String,
}

/// Envia a requisição e traduz as falhas mais comuns em mensagens para o usuário.
async fn send(request: RequestBuilder, service: &str) -> Result<reqwest::Response, String> {
    let response = request.send().await.map_err(|e| describe_network_error(service, &e))?;
    match response.status() {
        status if status.is_success() => Ok(response),
        status @ (StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) => Err(match locale() {
            Locale::PtBr => format!("{service} recusou a credencial (HTTP {}). Confira o valor e as permissões.", status.as_u16()),
            Locale::En => format!("{service} rejected the credential (HTTP {}). Check the value and the permissions.", status.as_u16()),
        }),
        StatusCode::NOT_FOUND => Err(match locale() {
            Locale::PtBr => format!("{service} não respondeu nesse endereço (HTTP 404). Confira a URL."),
            Locale::En => format!("{service} did not respond at this address (HTTP 404). Check the URL."),
        }),
        status => Err(match locale() {
            Locale::PtBr => format!("{service} respondeu com erro (HTTP {}). Tente novamente.", status.as_u16()),
            Locale::En => format!("{service} responded with an error (HTTP {}). Try again.", status.as_u16()),
        }),
    }
}

#[async_trait]
impl CredentialVerifier for HttpCredentialVerifier {
    async fn verify_integration(&self, kind: IntegrationKind, base_url: &str, token: &str) -> Result<String, String> {
        let service = kind.label();
        match kind {
            IntegrationKind::Gitlab => {
                let request = self.client.get(format!("{base_url}/api/v4/user")).header("PRIVATE-TOKEN", token);
                let user: GitlabUser = send(request, service).await?.json().await.map_err(|_| unexpected_response(service))?;
                Ok(format!("@{}", user.username))
            }
            IntegrationKind::Github => {
                let request = self
                    .client
                    .get(format!("{}/user", github_api_url(base_url)))
                    .bearer_auth(token)
                    .header("Accept", "application/vnd.github+json");
                let user: GithubUser = send(request, service).await?.json().await.map_err(|_| unexpected_response(service))?;
                Ok(format!("@{}", user.login))
            }
            IntegrationKind::Youtrack => {
                let request = self.client.get(format!("{base_url}/api/users/me?fields=login")).bearer_auth(token);
                let user: YoutrackUser = send(request, service).await?.json().await.map_err(|_| unexpected_response(service))?;
                Ok(user.login)
            }
        }
    }
}

fn describe_network_error(service: &str, error: &reqwest::Error) -> String {
    match (locale(), error.is_timeout(), error.is_connect()) {
        (Locale::PtBr, true, _) => format!("{service} não respondeu a tempo. Verifique a rede ou a VPN."),
        (Locale::En, true, _) => format!("{service} did not respond in time. Check the network or the VPN."),
        (Locale::PtBr, false, true) => format!("Não foi possível conectar ao {service}. Verifique o endereço, a rede ou a VPN."),
        (Locale::En, false, true) => format!("Could not connect to {service}. Check the address, the network or the VPN."),
        (Locale::PtBr, false, false) => format!("Falha ao falar com o {service}: {error}"),
        (Locale::En, false, false) => format!("Failed to talk to {service}: {error}"),
    }
}

fn unexpected_response(service: &str) -> String {
    match locale() {
        Locale::PtBr => format!("A resposta do {service} não é a esperada. Confira se a URL aponta para o servidor do {service}."),
        Locale::En => format!("The {service} response is not the expected one. Check that the URL points to the {service} server."),
    }
}
