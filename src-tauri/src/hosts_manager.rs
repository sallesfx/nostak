use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;
use std::process::Command; // 🛠️ Módulo nativo para executar comandos no SO

const START_MARKER: &str = "# --- NOSTAK BLOCK START ---";
const END_MARKER: &str = "# --- NOSTAK BLOCK END ---";

/// Valida e normaliza estritamente um domínio conforme RFC 1035 / RFC 1123,
/// prevenindo ataques de CRLF injection, null bytes e DNS hijacking em /etc/hosts.
pub fn validate_and_normalize_domain(raw: &str) -> Result<(String, String), String> {
    if raw.contains('\n') || raw.contains('\r') || raw.contains('\0') {
        return Err("Caractere de quebra de linha ou byte nulo detectado no domínio.".into());
    }

    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Domínio não pode ser vazio.".into());
    }

    if trimmed.contains(' ') || trimmed.contains('\t') {
        return Err("Espaço ou tabulação detectado no domínio.".into());
    }

    let clean = trimmed
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .split('/')
        .next()
        .unwrap_or("")
        .to_lowercase();

    let root = if let Some(stripped) = clean.strip_prefix("www.") {
        stripped.to_string()
    } else {
        clean
    };

    // Validação estrita de label DNS (RFC 1035 / RFC 1123)
    let is_valid = !root.is_empty()
        && root.len() <= 253
        && root.contains('.')
        && root.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                && !label.starts_with('-')
                && !label.ends_with('-')
        });

    if !is_valid {
        return Err(format!("Formato de FQDN inválido: {}", root));
    }

    let www = format!("www.{}", root);
    Ok((root, www))
}

/// Helper para retrocompatibilidade interna
#[allow(dead_code)]
pub fn normalize_domain(domain: &str) -> (String, String) {
    validate_and_normalize_domain(domain).unwrap_or_else(|_| (String::new(), String::new()))
}

/// Retorna o caminho do arquivo 'hosts' de acordo com o Sistema Operacional
pub fn get_hosts_path() -> &'static str {
    if cfg!(target_os = "windows") {
        r"C:\Windows\System32\drivers\etc\hosts"
    } else if cfg!(target_os = "macos") {
        "/private/etc/hosts"
    } else {
        "/etc/hosts"
    }
}

/// Limpa o cache de DNS do sistema operacional para garantir que os bloqueios
/// entrem em vigor instantaneamente em qualquer navegador ou aplicação.
pub fn flush_dns_cache() {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let _ = Command::new("ipconfig")
            .arg("/flushdns")
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }
    #[cfg(target_os = "macos")]
    {
        // No macOS: limpa a dscacheutil e reinicia o serviço mDNSResponder
        let _ = Command::new("dscacheutil").arg("-flushcache").output();
        let _ = Command::new("killall")
            .args(["-HUP", "mDNSResponder"])
            .output();
    }
    #[cfg(target_os = "linux")]
    {
        // No Linux (distros modernas com systemd-resolved, como Linux Mint e Ubuntu)
        let _ = Command::new("resolvectl").arg("flush-caches").output();
    }
}

/// Escreve de forma atômica no arquivo de destino utilizando arquivo temporário
/// com fsync e renomeação atômica (renameat no POSIX / MoveFileExW no Windows).
pub fn write_atomic_system_file(dest_path: &str, content: &str) -> io::Result<()> {
    // 1. Tenta substituição atômica no diretório pai caso o processo tenha permissão de pasta
    let target = Path::new(dest_path);
    let parent = target.parent().unwrap_or_else(|| Path::new("/"));
    let temp_path = parent.join(format!(".nostak_hosts_{}.tmp", std::process::id()));

    let atomic_result = (|| -> io::Result<()> {
        let mut temp_file = File::create(&temp_path)?;
        temp_file.write_all(content.as_bytes())?;
        temp_file.sync_all()?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(meta) = fs::metadata(dest_path) {
                let mut perms = meta.permissions();
                perms.set_mode(0o644);
                let _ = fs::set_permissions(&temp_path, perms);
            }
        }

        fs::rename(&temp_path, target)?;
        Ok(())
    })();

    match atomic_result {
        Ok(_) => Ok(()),
        Err(_e) => {
            let _ = fs::remove_file(&temp_path);
            // 2. Se falhar na criação do .tmp (ex: usuário tem permissão no arquivo /etc/hosts via ACL, mas não na pasta /etc),
            // tenta escrever e dar flush diretamente no arquivo destino.
            let mut file = File::options().write(true).truncate(true).open(dest_path)?;
            file.write_all(content.as_bytes())?;
            file.sync_all()?;
            Ok(())
        }
    }
}

/// Aplica o conteúdo do bloco no arquivo hosts via helper do Polkit ou pkexec tee como fallback
#[cfg(target_os = "linux")]
fn write_hosts_elevated(
    hosts_path: &str,
    full_content: &str,
    block_only: Option<&str>,
    is_clear: bool,
) -> io::Result<()> {
    use std::process::Stdio;

    // 1. Primeiro tenta o nostak-helper registrado no Polkit (sem senha interativa)
    let helper_path = "/usr/lib/nostak/nostak-helper";
    if Path::new(helper_path).exists() && (is_clear || block_only.is_some()) {
        let action = if is_clear { "clear" } else { "apply" };
        let mut child = Command::new("pkexec")
            .arg(helper_path)
            .arg(action)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?;

        if !is_clear {
            if let (Some(block), Some(mut stdin)) = (block_only, child.stdin.take()) {
                stdin.write_all(block.as_bytes())?;
                stdin.flush()?;
            }
        }

        let output = child.wait_with_output()?;
        if output.status.success() {
            return Ok(());
        }
        eprintln!(
            "[Nostak Polkit Helper] Falha com helper: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    // 2. Fallback para pkexec tee (recebe o conteúdo completo do arquivo hosts)
    let mut child = Command::new("pkexec")
        .args(["tee", hosts_path])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(full_content.as_bytes())?;
        stdin.flush()?;
    }

    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "pkexec falhou: {}. Verifique se o agente de autenticação PolicyKit está ativo.",
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        ));
    }

    Ok(())
}

/// Aplica o conteúdo do bloco no arquivo hosts via elevação nativa com AppleScript / Touch ID no macOS
#[cfg(target_os = "macos")]
fn write_hosts_elevated_macos(new_content: &str) -> io::Result<()> {
    // 1. Escreve o novo conteúdo sanitizado em um arquivo temporário seguro
    let temp_path = std::env::temp_dir().join(format!(".nostak_hosts_{}.tmp", std::process::id()));
    {
        let mut temp_file = File::create(&temp_path)?;
        temp_file.write_all(new_content.as_bytes())?;
        temp_file.sync_all()?;
    }

    let temp_str = temp_path.to_string_lossy();
    // 2. Executa cópia atômica com permissões 644 root:wheel e flush de DNS nativo via osascript
    let shell_cmd = format!(
        "cp '{temp}' /private/etc/hosts && chmod 644 /private/etc/hosts && chown root:wheel /private/etc/hosts && dscacheutil -flushcache && killall -HUP mDNSResponder",
        temp = temp_str.replace('\'', "'\\''")
    );

    let apple_script = format!(
        "do shell script \"{}\" with administrator privileges",
        shell_cmd.replace('\\', "\\\\").replace('\"', "\\\"")
    );

    let output = Command::new("osascript")
        .arg("-e")
        .arg(apple_script)
        .output();

    let _ = fs::remove_file(&temp_path);

    let out = output?;
    if !out.status.success() {
        let err_msg = String::from_utf8_lossy(&out.stderr);
        if err_msg.contains("User canceled") || err_msg.contains("-128") {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Autorização cancelada pelo usuário no macOS.",
            ));
        }
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("Falha na autorização do macOS: {}", err_msg.trim()),
        ));
    }

    Ok(())
}

/// Escreve no arquivo hosts de forma atômica e segura.
/// Se faltarem privilégios, eleva via canal seguro stdin com helper Polkit no Linux (recebendo
/// apenas o bloco de domínios em `block_only`) ou osascript no macOS.
fn write_hosts_file(
    full_content: &str,
    block_only: Option<&str>,
    is_clear: bool,
) -> io::Result<()> {
    let hosts_path = get_hosts_path();

    match write_atomic_system_file(hosts_path, full_content) {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
            #[cfg(target_os = "linux")]
            {
                write_hosts_elevated(hosts_path, full_content, block_only, is_clear)
            }
            #[cfg(target_os = "macos")]
            {
                let _ = (block_only, is_clear);
                write_hosts_elevated_macos(full_content)
            }
            #[cfg(not(any(target_os = "linux", target_os = "macos")))]
            {
                let _ = (block_only, is_clear);
                Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "Permissão negada. Execute o aplicativo como Administrador para alterar o arquivo hosts.",
                ))
            }
        }
        Err(e) => Err(e),
    }
}

/// Cria ou atualiza o backup do arquivo hosts original antes de qualquer alteração,
/// garantindo que reflita o estado seguro limpo pré-sessão.
pub fn create_backup() -> io::Result<()> {
    let hosts_path = get_hosts_path();
    let backup_path = format!("{}.nostak.bak", hosts_path);

    if let Ok(content) = fs::read_to_string(hosts_path) {
        if !Path::new(&backup_path).exists()
            || (!content.contains(START_MARKER) && !content.is_empty())
        {
            let _ = fs::write(&backup_path, content);
        }
    }
    Ok(())
}

/// Gera o bloco de texto para injeção no arquivo hosts, apontando domínios
/// para 0.0.0.0 (IPv4) e ::1 (IPv6) de forma dual-stack resiliente ao Happy Eyeballs (RFC 8305).
pub fn build_hosts_block(domains: &[&str]) -> String {
    let mut domain_set = HashSet::new();
    for domain in domains {
        if let Ok((root, www)) = validate_and_normalize_domain(domain) {
            domain_set.insert(root);
            domain_set.insert(www);
        }
    }

    let mut sorted_domains: Vec<_> = domain_set.into_iter().collect();
    sorted_domains.sort();

    let mut new_block = String::new();
    new_block.push_str(&format!("{}\n", START_MARKER));
    for domain in sorted_domains {
        new_block.push_str(&format!("0.0.0.0 {}\n", domain));
        new_block.push_str(&format!("::1 {}\n", domain));
    }
    new_block.push_str(END_MARKER);
    new_block
}

/// Remove o bloco do Nostak de um conteúdo textual do arquivo hosts sem duplicar linhas base.
pub fn strip_block_from_hosts_content(existing: &str) -> String {
    let mut filtered_lines = Vec::new();
    let mut inside_block = false;

    for line in existing.lines() {
        if line.trim() == START_MARKER {
            inside_block = true;
            continue;
        }
        if line.trim() == END_MARKER {
            inside_block = false;
            continue;
        }
        if !inside_block {
            filtered_lines.push(line);
        }
    }

    while filtered_lines.last().is_some_and(|l| l.trim().is_empty()) {
        filtered_lines.pop();
    }

    let mut out = filtered_lines.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

/// Constrói de forma pura e idempotente o novo conteúdo do arquivo hosts com o bloco aplicado.
pub fn apply_block_to_hosts_content(existing: &str, domains: &[&str]) -> String {
    let base = strip_block_from_hosts_content(existing);
    let new_block = build_hosts_block(domains);
    if base.is_empty() {
        format!("{}\n", new_block)
    } else {
        format!("{}\n{}\n", base, new_block)
    }
}

/// Adiciona uma lista de sites ao arquivo hosts apontando para 0.0.0.0 (IPv4) e ::1 (IPv6)
pub fn block_domains(domains: &[&str]) -> io::Result<()> {
    let has_valid_domain = domains
        .iter()
        .any(|d| validate_and_normalize_domain(d).is_ok());

    if !has_valid_domain {
        if has_active_blocks() {
            unblock_domains()?;
        }
        return Ok(());
    }

    create_backup()?;

    let hosts_path = get_hosts_path();
    let raw_content = fs::read_to_string(hosts_path).unwrap_or_default();
    let new_block = build_hosts_block(domains);
    let full_text = apply_block_to_hosts_content(&raw_content, domains);

    write_hosts_file(&full_text, Some(&new_block), false)?;
    flush_dns_cache();

    println!("[Nostak] Domínios bloqueados e cache de DNS limpo!");
    Ok(())
}

/// Verifica se existem bloqueios ativos do Nostak no arquivo hosts
pub fn has_active_blocks() -> bool {
    let hosts_path = get_hosts_path();
    match fs::read_to_string(hosts_path) {
        Ok(content) => content.contains(START_MARKER),
        Err(_) => false,
    }
}

/// Remove o bloco de domínios bloqueados pelo Nostak do arquivo hosts
pub fn unblock_domains() -> io::Result<()> {
    let hosts_path = get_hosts_path();
    let content = match fs::read_to_string(hosts_path) {
        Ok(c) => c,
        Err(_) => return Ok(()),
    };

    if !content.contains(START_MARKER) {
        return Ok(());
    }

    let new_content = strip_block_from_hosts_content(&content);
    write_hosts_file(&new_content, None, true)?;
    flush_dns_cache();

    println!("[Nostak] Domínios desbloqueados e cache de DNS limpo!");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_domain() {
        assert_eq!(
            normalize_domain("https://www.YouTube.com/watch?v=123"),
            ("youtube.com".to_string(), "www.youtube.com".to_string())
        );
        assert_eq!(
            normalize_domain("  reddit.com/r/rust "),
            ("reddit.com".to_string(), "www.reddit.com".to_string())
        );
    }

    #[test]
    fn test_validate_and_normalize_domain_security() {
        // Domínios válidos
        assert_eq!(
            validate_and_normalize_domain("https://www.globo.com/noticias"),
            Ok(("globo.com".to_string(), "www.globo.com".to_string()))
        );
        assert_eq!(
            validate_and_normalize_domain("sub.dominio.co.uk"),
            Ok((
                "sub.dominio.co.uk".to_string(),
                "www.sub.dominio.co.uk".to_string()
            ))
        );

        // Bloqueio de CRLF Injection e Quebra de Linha
        assert!(validate_and_normalize_domain("example.com\n192.168.1.50 evil.com").is_err());
        assert!(validate_and_normalize_domain("example.com\r\n0.0.0.0 bad.org").is_err());
        assert!(validate_and_normalize_domain("example.com\r").is_err());
        assert!(validate_and_normalize_domain("example.com\0evil.com").is_err());

        // Bloqueio de espaços e caracteres inválidos
        assert!(validate_and_normalize_domain("example .com").is_err());
        assert!(validate_and_normalize_domain("example.com 127.0.0.1").is_err());

        // Bloqueio de violações RFC 1035 / 1123
        assert!(validate_and_normalize_domain("-badlabel.com").is_err());
        assert!(validate_and_normalize_domain("badlabel-.com").is_err());
        assert!(validate_and_normalize_domain("localhost").is_err()); // Deve conter '.'
        assert!(validate_and_normalize_domain("").is_err());
    }

    #[test]
    fn test_write_atomic_system_file() {
        let temp_dir = std::env::temp_dir();
        let target_path = temp_dir.join(format!(
            "nostak_atomic_hosts_test_{}.txt",
            std::process::id()
        ));
        let dest_str = target_path.to_str().unwrap();

        let initial_content = "127.0.0.1 localhost\n::1 localhost\n";
        assert!(write_atomic_system_file(dest_str, initial_content).is_ok());

        assert!(target_path.exists());
        let read_back = fs::read_to_string(&target_path).unwrap();
        assert_eq!(read_back, initial_content);

        // Atualização atômica subsequente
        let updated_content = "127.0.0.1 localhost\n127.0.0.1 nostak.local\n";
        assert!(write_atomic_system_file(dest_str, updated_content).is_ok());

        let read_back_updated = fs::read_to_string(&target_path).unwrap();
        assert_eq!(read_back_updated, updated_content);

        // Limpeza
        let _ = fs::remove_file(target_path);
    }

    #[test]
    fn test_build_hosts_block_ipv4_and_ipv6() {
        let block = build_hosts_block(&["https://youtube.com/watch", "reddit.com"]);

        assert!(block.starts_with(START_MARKER));
        assert!(block.ends_with(END_MARKER));

        // Valida que ambos os domínios e seus www possuem 0.0.0.0 (IPv4) e ::1 (IPv6)
        assert!(block.contains("0.0.0.0 youtube.com\n"));
        assert!(block.contains("::1 youtube.com\n"));
        assert!(block.contains("0.0.0.0 www.youtube.com\n"));
        assert!(block.contains("::1 www.youtube.com\n"));

        assert!(block.contains("0.0.0.0 reddit.com\n"));
        assert!(block.contains("::1 reddit.com\n"));
        assert!(block.contains("0.0.0.0 www.reddit.com\n"));
        assert!(block.contains("::1 www.reddit.com\n"));
    }

    #[test]
    fn test_apply_block_idempotent_no_duplication() {
        let base = "127.0.0.1 localhost\n::1 localhost\n";
        let mut content = base.to_string();
        let first = apply_block_to_hosts_content(&content, &["youtube.com"]);
        content = first.clone();

        for _ in 0..4 {
            content = apply_block_to_hosts_content(&content, &["youtube.com"]);
        }

        assert_eq!(content, first);
        assert_eq!(content.matches("127.0.0.1 localhost").count(), 1);
        assert_eq!(content.matches(START_MARKER).count(), 1);
        assert_eq!(content.matches(END_MARKER).count(), 1);

        let stripped = strip_block_from_hosts_content(&content);
        assert_eq!(stripped, base);
    }
}
