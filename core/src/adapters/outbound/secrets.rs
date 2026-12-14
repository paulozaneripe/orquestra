//! Cofre de segredos do sistema operacional (Windows Credential Manager via crate keyring).
use crate::application::ports::SecretStore;
use crate::domain::locale::tr;

/// Todas as entradas ficam sob este serviço no Gerenciador de Credenciais do Windows.
const SERVICE: &str = "Orquestra";

pub struct KeyringSecretStore;

impl SecretStore for KeyringSecretStore {
    fn set(&self, name: &str, secret: &str) -> Result<(), String> {
        let entry = open_entry(name)?;
        entry.set_password(secret).map_err(|e| {
            format!("{}: {e}", tr("não foi possível guardar o segredo no cofre do sistema", "could not store the secret in the system vault"))
        })
    }

    fn get(&self, name: &str) -> Result<Option<String>, String> {
        let entry = open_entry(name)?;
        match entry.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(format!("{}: {e}", tr("não foi possível ler o segredo do cofre do sistema", "could not read the secret from the system vault"))),
        }
    }

    fn delete(&self, name: &str) -> Result<(), String> {
        let entry = open_entry(name)?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => {
                Err(format!("{}: {e}", tr("não foi possível apagar o segredo do cofre do sistema", "could not delete the secret from the system vault")))
            }
        }
    }
}

fn open_entry(name: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, name).map_err(|e| format!("{}: {e}", tr("cofre do sistema indisponível", "system vault unavailable")))
}
