//! Processos que o núcleo cria (as CLIs dos provedores, o git) morrem junto com ele.
//!
//! No Windows, encerrar um processo não encerra os filhos dele: quando o app fecha ou reinicia o núcleo no meio de uma
//! resposta, o `claude`/`codex` continuava rodando sozinho até o fim, gastando a cota da assinatura (visto em 10/12).
//! O núcleo entra num Job Object que encerra todos os processos dele quando o último identificador fecha, o que o
//! sistema faz quando o núcleo termina, de qualquer jeito que termine.

/// Prende os processos criados daqui em diante ao tempo de vida do núcleo. Sem conseguir, segue como antes (avisa no log).
#[cfg(windows)]
pub fn end_with_core() {
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    // SAFETY: chamadas da API do Windows com estruturas inicializadas aqui; o identificador do job fica aberto de
    // propósito até o fim do processo (é o fechamento dele que encerra os filhos).
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            eprintln!("[orquestra-core] job dos processos filhos não criado: {}", std::io::Error::last_os_error());
            return;
        }
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let size = std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
        let configured = SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(), size);
        if configured == 0 || AssignProcessToJobObject(job, GetCurrentProcess()) == 0 {
            eprintln!("[orquestra-core] processos filhos não presos ao núcleo: {}", std::io::Error::last_os_error());
        }
    }
}

#[cfg(not(windows))]
pub fn end_with_core() {}
