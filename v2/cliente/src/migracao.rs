//! Lincast Chat became Linchat in 1.0. This moves what the old name left on
//! the machine: settings, cache, executables, launcher entry and autostart.

use std::path::{Path, PathBuf};

use crate::ui::atualizacao::{exe_do_app, troca_arquivo};

const ANTIGO: &str = "lincast-chat";
const NOVO: &str = "linchat";

/// Runs before anything reads the settings. When the executable itself was
/// renamed, starts the new one in place of this process.
pub fn roda() {
    if let (Some(velho), Some(novo)) = (
        directories::ProjectDirs::from("", "", ANTIGO),
        directories::ProjectDirs::from("", "", NOVO),
    ) {
        move_pasta(velho.config_dir(), novo.config_dir());
        move_pasta(velho.cache_dir(), novo.cache_dir());
    }
    let direto = std::env::current_exe().is_ok_and(|e| e.file_name() == Some(ANTIGO.as_ref()));
    let trocado = exe_do_app()
        .filter(|e| e.file_name() == Some(ANTIGO.as_ref()))
        .and_then(|e| renomeia_executaveis(&e));
    if let Some(base) = directories::BaseDirs::new() {
        renomeia_entradas(base.data_dir(), base.config_dir());
    }
    // Opened through a wrapper (`ld.so app`), the new file cannot run by itself.
    if let (true, Some(app)) = (direto, trocado) {
        use std::os::unix::process::CommandExt;
        let erro = std::process::Command::new(&app)
            .args(std::env::args_os().skip(1))
            .exec();
        eprintln!("[migracao] não consegui abrir {}: {erro}", app.display());
    }
}

/// Never over an existing folder: the new one wins.
fn move_pasta(velha: &Path, nova: &Path) {
    if velha.is_dir()
        && !nova.exists()
        && let Err(e) = std::fs::rename(velha, nova)
    {
        eprintln!("[migracao] {}: {e}", velha.display());
    }
}

/// `lincast-chat` and `concord-audio` become `linchat` and `linchat-audio`; the
/// old name stays as a link, for shortcuts that call it. `None` when the folder
/// is not writable (installed by a package): the app keeps running as it is.
fn renomeia_executaveis(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    let (novo, audio) = (dir.join(NOVO), dir.join("concord-audio"));
    if audio.is_file() {
        troca_arquivo(&audio, &dir.join("linchat-audio")).ok()?;
    }
    troca_arquivo(exe, &novo).ok()?;
    let elo = dir.join("lincast-chat.elo");
    let _ = std::fs::remove_file(&elo);
    std::os::unix::fs::symlink(NOVO, &elo).ok()?;
    std::fs::rename(&elo, exe).ok()?;
    let _ = std::fs::remove_file(audio);
    Some(novo)
}

fn renomeia_entradas(dados: &Path, config: &Path) {
    for pasta in [dados.join("applications"), config.join("autostart")] {
        let velha = pasta.join("lincast-chat.desktop");
        let Ok(texto) = std::fs::read_to_string(&velha) else {
            continue;
        };
        let nova = pasta.join("linchat.desktop");
        if !nova.exists()
            && std::fs::write(&nova, converte_entrada(&texto, |p| p.is_file())).is_err()
        {
            continue;
        }
        let _ = std::fs::remove_file(velha);
    }
    let icones = dados.join("icons/hicolor/256x256/apps");
    let _ = std::fs::rename(icones.join("lincast-chat.png"), icones.join("linchat.png"));
}

/// The entry with the new name. A path in `Exec` only changes when the new
/// executable is there; the rest of the command (a wrapper) stays.
fn converte_entrada(texto: &str, existe: impl Fn(&Path) -> bool) -> String {
    texto
        .lines()
        .filter(|l| !l.starts_with("MimeType="))
        .map(|l| {
            let l = match l.strip_prefix("Exec=") {
                Some(cmd) => {
                    let palavras: Vec<String> = cmd
                        .split(' ')
                        .map(|p| match p.strip_suffix(ANTIGO) {
                            Some(dir) if existe(Path::new(&format!("{dir}{NOVO}"))) => {
                                format!("{dir}{NOVO}")
                            }
                            _ => p.to_string(),
                        })
                        .collect();
                    format!("Exec={}", palavras.join(" "))
                }
                None => l.replace("Lincast Chat", "Linchat").replace(ANTIGO, NOVO),
            };
            l + "\n"
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entrada_troca_nome_e_so_troca_o_caminho_que_existe() {
        let velha = "[Desktop Entry]\nName=Lincast Chat\nExec=/a/lincast-chat %u\nIcon=lincast-chat\nStartupWMClass=lincast-chat\nMimeType=x-scheme-handler/concord;\n";
        assert_eq!(
            converte_entrada(velha, |p| p == Path::new("/a/linchat")),
            "[Desktop Entry]\nName=Linchat\nExec=/a/linchat %u\nIcon=linchat\nStartupWMClass=linchat\n"
        );
        assert!(converte_entrada(velha, |_| false).contains("Exec=/a/lincast-chat %u\n"));
        assert_eq!(
            converte_entrada("Exec=/lib/ld.so /a/lincast-chat", |_| true),
            "Exec=/lib/ld.so /a/linchat\n"
        );
    }

    #[test]
    fn instalacao_antiga_vira_a_nova() {
        let raiz = std::env::temp_dir().join(format!("linchat-migra-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        let (bin, dados, config) = (raiz.join("bin"), raiz.join("share"), raiz.join("cfg"));
        for d in [&bin, &dados.join("applications"), &config.join("autostart")] {
            std::fs::create_dir_all(d).unwrap();
        }
        let exe = bin.join("lincast-chat");
        std::fs::write(&exe, "app").unwrap();
        std::fs::write(bin.join("concord-audio"), "audio").unwrap();
        let entrada = format!("Name=Lincast Chat\nExec={}\n", exe.display());
        for p in [dados.join("applications"), config.join("autostart")] {
            std::fs::write(p.join("lincast-chat.desktop"), &entrada).unwrap();
        }

        let novo = renomeia_executaveis(&exe).unwrap();
        renomeia_entradas(&dados, &config);

        let le = |p: PathBuf| std::fs::read_to_string(p).unwrap();
        assert_eq!(le(novo.clone()), "app");
        assert_eq!(le(bin.join("linchat-audio")), "audio");
        assert!(!bin.join("concord-audio").exists());
        assert_eq!(
            std::fs::canonicalize(&exe).unwrap(),
            std::fs::canonicalize(&novo).unwrap()
        );
        let esperado = format!("Name=Linchat\nExec={}\n", novo.display());
        for p in [dados.join("applications"), config.join("autostart")] {
            assert_eq!(le(p.join("linchat.desktop")), esperado);
            assert!(!p.join("lincast-chat.desktop").exists());
        }

        // Settings: moved once, and never over the new folder.
        std::fs::create_dir_all(raiz.join("velha")).unwrap();
        std::fs::write(raiz.join("velha/sessao"), "s").unwrap();
        move_pasta(&raiz.join("velha"), &raiz.join("nova"));
        assert_eq!(le(raiz.join("nova/sessao")), "s");
        std::fs::create_dir_all(raiz.join("velha")).unwrap();
        move_pasta(&raiz.join("velha"), &raiz.join("nova"));
        assert_eq!(le(raiz.join("nova/sessao")), "s");
        let _ = std::fs::remove_dir_all(&raiz);
    }
}
