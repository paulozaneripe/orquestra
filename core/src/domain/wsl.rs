//! Correspondência entre o compartilhamento do Windows e o caminho da mesma distribuição.
use std::path::PathBuf;

pub struct WslPath {
    pub distro: String,
    pub linux: String,
    root: String,
}

impl WslPath {
    pub fn parse(path: &str) -> Option<Self> {
        let path = path.replace('\\', "/");
        let path = path.strip_prefix("//")?;
        let path = if path.get(..6).is_some_and(|p| p.eq_ignore_ascii_case("?/UNC/")) { &path[6..] } else { path };
        let (host, rest) = path.split_once('/')?;
        if !host.eq_ignore_ascii_case("wsl.localhost") && !host.eq_ignore_ascii_case("wsl$") {
            return None;
        }
        let (distro, relative) = rest.split_once('/').unwrap_or((rest, ""));
        if distro.is_empty() || distro.starts_with('-') || matches!(distro, "." | "..") {
            return None;
        }
        Some(Self {
            distro: distro.to_string(),
            linux: format!("/{relative}"),
            root: format!(r"\\{host}\{distro}"),
        })
    }

    pub fn unc(&self, linux: &str) -> Option<PathBuf> {
        let relative = linux.strip_prefix('/')?;
        if relative.contains(['\\', ':']) || relative.split('/').any(|s| s == "..") {
            return None;
        }
        Some(PathBuf::from(format!(r"{}\{}", self.root, relative.replace('/', r"\"))))
    }

    pub fn instruction(&self) -> String {
        let quote = |s: &str| format!("'{}'", s.replace('\'', "''"));
        let prefix = format!("wsl.exe --distribution {} --cd {} --exec git", quote(&self.distro), quote(&self.linux));
        format!("\n  WSL (PowerShell): {prefix} status. {}", super::locale::tr(
            "Use esse prefixo para todo comando Git permitido nesta pasta, inclusive commit e push quando autorizados. Use as credenciais e assinatura da distribuição. Não altere safe.directory.",
            "Use this prefix for every allowed Git command in this folder, including commit and push when authorized. Use the distribution's credentials and signing configuration. Do not change safe.directory."
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn maps_only_wsl_shares_and_preserves_case() {
        for path in [r"\\wsl.localhost\Debian\home\Ação x", "//WSL$/Debian/home/Ação x", r"\\?\UNC\wsl$\Debian\home\Ação x"] {
            let wsl = WslPath::parse(path).unwrap();
            assert_eq!(wsl.distro, "Debian");
            assert_eq!(wsl.linux, "/home/Ação x");
            assert_eq!(WslPath::parse(wsl.unc(&wsl.linux).unwrap().to_str().unwrap()).unwrap().linux, wsl.linux);
            assert!(wsl.unc("/../x").is_none());
        }
        for path in [r"C:\work", r"\\server\Debian\home", "//wsl.localhost.evil/share", "//wsl$/--help/x"] {
            assert!(WslPath::parse(path).is_none());
        }
    }
}
