//! Real name and icon of a program that is playing sound. PipeWire only knows
//! "Chromium", "java" or "wine64-preloader"; the shortcuts installed (`.desktop`),
//! the Steam library and the icon theme know the rest.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::atividade;

#[derive(Debug, Clone, PartialEq)]
pub struct Programa {
    pub nome: String,
    pub icone: Option<PathBuf>,
}

/// One shortcut.
struct Atalho {
    nome: String,
    icone: String,
    exec: String,
    /// What a process may call itself: file name, window class, executables.
    chaves: Vec<String>,
    oculto: bool,
}

pub struct Instalados {
    atalhos: Vec<Atalho>,
    /// Folders of the icon theme in use, then of the ones it falls back to.
    temas: Vec<PathBuf>,
    /// Games added to Steam by hand.
    fora_da_steam: HashMap<u32, String>,
}

/// Launchers whose Minecraft runs as a bare "java".
const DO_MINECRAFT: [&str; 6] = [
    "freesmlauncher",
    "prismlauncher",
    "polymc",
    "multimc",
    "atlauncher",
    "minecraftlauncher",
];

/// Names that many programs share: they say nothing about which one it is.
const NOMES_VAZIOS: [&str; 6] = [
    "chromium",
    "electron",
    "webrtcvoiceengine",
    "audiosrc",
    "sdlapplication",
    "semnome",
];

/// The same name in every spelling: "Brave-bin", "brave bin.exe" and "brave".
fn chave(s: &str) -> String {
    let s = s.to_lowercase();
    let s = s.strip_suffix(".desktop").unwrap_or(&s);
    let s = s.strip_suffix(".exe").unwrap_or(s);
    let mut s: String = s
        .chars()
        .filter(|c| !matches!(c, ' ' | '_' | '.' | '-'))
        .collect();
    for fim in ["wrapped", "stable", "bin"] {
        if let Some(menor) = s.strip_suffix(fim).filter(|m| m.len() > 2) {
            s = menor.to_string();
        }
    }
    s
}

fn base(caminho: &str) -> &str {
    caminho.rsplit(['/', '\\']).next().unwrap_or("")
}

fn pastas_de_dados() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(casa) = std::env::var_os("HOME").map(PathBuf::from) {
        v.push(casa.join(".local/share"));
        v.push(casa.join(".local/share/flatpak/exports/share"));
    }
    let sistema = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
    v.extend(sistema.split(':').filter(|p| !p.is_empty()).map(Into::into));
    v.extend(
        [
            "/usr/local/share",
            "/usr/share",
            "/var/lib/flatpak/exports/share",
        ]
        .map(PathBuf::from),
    );
    let mut vistas = std::collections::HashSet::new();
    v.retain(|p| vistas.insert(p.clone()));
    v
}

/// The executables a shortcut runs, without wrappers (`env`, `flatpak run`).
fn executaveis(exec: &str) -> Vec<String> {
    let mut termos = exec
        .split_whitespace()
        .map(|t| t.trim_matches(['"', '\'']))
        .filter(|t| !t.is_empty());
    let mut fica = Vec::new();
    if base(termos.clone().next().unwrap_or("")) == "flatpak" {
        fica.extend(termos.filter_map(|t| t.strip_prefix("--command=").map(chave)));
        return fica;
    }
    let Some(programa) = termos.find(|t| {
        !t.contains('=')
            && !t.starts_with('-')
            && !atividade::EXECUTORES_GENERICOS.contains(&base(t).to_lowercase().as_str())
    }) else {
        return fica;
    };
    fica.push(chave(base(programa)));
    let caminho = if programa.starts_with('/') {
        PathBuf::from(programa)
    } else {
        Path::new("/usr/bin").join(programa)
    };
    // `/usr/bin/x` is often a link or a small script to the real one.
    if let Ok(real) = caminho.canonicalize() {
        fica.push(chave(base(&real.to_string_lossy())));
        let script = atividade::executaveis_do_script(&real.to_string_lossy());
        // Not the interpreter nor the commands it uses on the way.
        let comando = |s: &&String| Path::new("/usr/bin").join(s).exists();
        fica.extend(script.iter().filter(|s| !comando(s)).map(|s| chave(s)));
    }
    fica
}

fn le_atalho(id: &str, texto: &str) -> Option<Atalho> {
    let secao = texto.split("[Desktop Entry]").nth(1)?;
    let secao = secao.split("\n[").next()?;
    let campo = |nome: &str| {
        secao
            .lines()
            .find_map(|l| l.strip_prefix(nome)?.trim_start().strip_prefix('='))
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };
    // Discord creates hidden "discord-<id>" ones without an icon that point to
    // any emulator or to `java`.
    let icone = campo("Icon")?;
    let exec = campo("Exec").unwrap_or_default().to_lowercase();
    let mut chaves = vec![chave(id)];
    if let Some((_, fim)) = id.rsplit_once('.') {
        chaves.push(chave(fim));
    }
    chaves.extend(campo("StartupWMClass").map(|c| chave(&c)));
    chaves.extend(executaveis(&campo("Exec").unwrap_or_default()));
    chaves.retain(|c| !c.is_empty());
    Some(Atalho {
        nome: campo("Name[pt_BR]").or_else(|| campo("Name"))?,
        icone,
        exec,
        chaves,
        oculto: campo("NoDisplay").is_some_and(|v| v.eq_ignore_ascii_case("true")),
    })
}

fn tema_de_icones() -> Vec<String> {
    let Some(config) = directories::BaseDirs::new().map(|d| d.config_dir().to_path_buf()) else {
        return Vec::new();
    };
    [
        ("gtk-3.0/settings.ini", "gtk-icon-theme-name="),
        ("gtk-4.0/settings.ini", "gtk-icon-theme-name="),
        ("kdeglobals", "Theme="),
    ]
    .iter()
    .filter_map(|(arquivo, campo)| {
        let texto = std::fs::read_to_string(config.join(arquivo)).ok()?;
        let texto = match arquivo.starts_with("kde") {
            true => texto.split("[Icons]").nth(1)?.split("\n[").next()?,
            false => &texto,
        };
        texto
            .lines()
            .find_map(|l| l.strip_prefix(campo))
            .map(|t| t.trim().trim_matches('"').to_string())
    })
    .collect()
}

/// Folders of the theme in use and of what it inherits, `hicolor` last.
fn pastas_de_tema(dados: &[PathBuf]) -> Vec<PathBuf> {
    let mut bases: Vec<PathBuf> = std::env::var_os("HOME")
        .map(|c| PathBuf::from(c).join(".icons"))
        .into_iter()
        .collect();
    bases.extend(dados.iter().map(|d| d.join("icons")));
    let mut nomes = tema_de_icones();
    let mut i = 0;
    while i < nomes.len() && i < 12 {
        let herda = bases.iter().find_map(|b| {
            let t = std::fs::read_to_string(b.join(&nomes[i]).join("index.theme")).ok()?;
            Some(
                t.lines()
                    .find_map(|l| l.strip_prefix("Inherits="))?
                    .to_string(),
            )
        });
        for h in herda.iter().flat_map(|h| h.split(',')).map(str::trim) {
            if h != "hicolor" && !nomes.iter().any(|n| n == h) {
                nomes.push(h.to_string());
            }
        }
        i += 1;
    }
    nomes.push("hicolor".into());
    nomes
        .iter()
        .flat_map(|n| bases.iter().map(move |b| b.join(n)))
        .filter(|p| p.is_dir())
        .collect()
}

impl Instalados {
    pub fn carrega() -> Self {
        let dados = pastas_de_dados();
        let mut atalhos: Vec<Atalho> = dados
            .iter()
            .filter_map(|d| std::fs::read_dir(d.join("applications")).ok())
            .flat_map(|entradas| entradas.flatten())
            .filter_map(|e| {
                let nome = e.file_name().to_string_lossy().into_owned();
                let id = nome.strip_suffix(".desktop")?;
                le_atalho(id, &std::fs::read_to_string(e.path()).ok()?)
            })
            .collect();
        atalhos.sort_by_key(|a| a.oculto);
        Self {
            atalhos,
            temas: pastas_de_tema(&dados),
            fora_da_steam: atividade::atalhos_nao_steam(),
        }
    }

    fn icone(&self, nome: &str) -> Option<PathBuf> {
        if nome.starts_with('/') {
            return Some(PathBuf::from(nome)).filter(|p| p.is_file());
        }
        let nome = nome
            .strip_suffix(".png")
            .or_else(|| nome.strip_suffix(".svg"))
            .unwrap_or(nome);
        let arquivo = |pasta: PathBuf| {
            ["svg", "png"]
                .iter()
                .map(|ext| pasta.join(format!("{nome}.{ext}")))
                .find(|p| p.is_file())
        };
        const TAMANHOS: [&str; 7] = ["64", "48", "96", "128", "256", "512", "32"];
        self.temas
            .iter()
            .find_map(|t| {
                TAMANHOS
                    .iter()
                    .find_map(|n| {
                        arquivo(t.join(format!("{n}x{n}/apps")))
                            .or_else(|| arquivo(t.join("apps").join(n)))
                    })
                    .or_else(|| arquivo(t.join("scalable/apps")))
                    .or_else(|| arquivo(t.join("apps/scalable")))
            })
            .or_else(|| arquivo("/usr/share/pixmaps".into()))
    }

    fn atalho(&self, procurada: &str) -> Option<&Atalho> {
        let k = chave(procurada);
        if k.is_empty() {
            return None;
        }
        self.atalhos
            .iter()
            .find(|a| a.chaves[0] == k)
            .or_else(|| self.atalhos.iter().find(|a| a.chaves.contains(&k)))
            .or_else(|| self.atalhos.iter().find(|a| chave(&a.nome) == k))
    }

    fn da_steam(&self, ambiente: &[u8]) -> Option<Programa> {
        if let Some(n) = atividade::appid_do_atalho(ambiente)
            .and_then(|id| Some((id, self.fora_da_steam.get(&id)?)))
        {
            return Some(Programa {
                nome: n.1.clone(),
                icone: self.icone_da_steam(&n.0.to_string()),
            });
        }
        let id = atividade::variavel_do_ambiente(ambiente, "SteamAppId")?;
        Some(Programa {
            nome: atividade::nome_do_app_steam(&id)?,
            icone: self.icone_da_steam(&id),
        })
    }

    fn icone_da_steam(&self, id: &str) -> Option<PathBuf> {
        // In the cache the icon is the only file named by a SHA-1.
        let do_cache = atividade::raizes_steam().into_iter().find_map(|r| {
            std::fs::read_dir(r.join("appcache/librarycache").join(id))
                .ok()?
                .flatten()
                .map(|e| e.path())
                .find(|p| {
                    p.extension().is_some_and(|e| e == "jpg")
                        && p.file_stem().is_some_and(|n| {
                            n.len() == 40
                                && n.to_string_lossy().chars().all(|c| c.is_ascii_hexdigit())
                        })
                })
        });
        self.icone(&format!("steam_icon_{id}"))
            .or(do_cache)
            .or_else(|| self.icone("applications-games"))
    }

    fn do_atalho(&self, a: &Atalho) -> Programa {
        Programa {
            nome: a.nome.clone(),
            icone: self.icone(&a.icone),
        }
    }

    /// `nome` and `binario` as `linchat-audio listar` gives them.
    pub fn identifica(&self, nome: &str, binario: &str, pid: u32) -> Programa {
        let proc = Path::new("/proc").join(pid.to_string());
        let ambiente = std::fs::read(proc.join("environ")).unwrap_or_default();
        let exe = std::fs::read_link(proc.join("exe"))
            // The mark of a program updated while it was open.
            .map(|e| {
                e.to_string_lossy()
                    .trim_end_matches(" (deleted)")
                    .to_string()
            })
            .unwrap_or_default();
        let args = std::fs::read(proc.join("cmdline")).unwrap_or_default();
        let args = String::from_utf8_lossy(&args).into_owned();
        self.da_steam(&ambiente)
            .or_else(|| self.do_appimage(&ambiente, &exe))
            .unwrap_or_else(|| {
                let jogo = || {
                    let programa = args.split('\0').next().filter(|a| !a.is_empty())?;
                    let jogos = crate::jogos_detectaveis::indice()?;
                    jogos.acha(programa).map(str::to_string)
                };
                self.pelos_nomes(nome, binario, &exe, &args, jogo())
            })
    }

    /// An AppImage that is running carries its own shortcut and icon.
    fn do_appimage(&self, ambiente: &[u8], exe: &str) -> Option<Programa> {
        let pasta = atividade::variavel_do_ambiente(ambiente, "APPDIR")?;
        // Whatever an AppImage opens inherits its variables.
        if !exe.starts_with(&pasta) {
            return None;
        }
        let atalho = std::fs::read_dir(&pasta).ok()?.flatten().find_map(|e| {
            let p = e.path();
            (p.extension()? == "desktop").then_some(())?;
            le_atalho("", &std::fs::read_to_string(&p).ok()?)
        })?;
        let dentro = ["svg", "png"]
            .iter()
            .map(|x| Path::new(&pasta).join(format!("{}.{x}", atalho.icone)))
            .find(|p| p.is_file());
        Some(Programa {
            icone: dentro.or_else(|| self.icone(&atalho.icone)),
            nome: atalho.nome,
        })
    }

    /// `jogo`: the name in Discord's list of games, if it is there.
    fn pelos_nomes(
        &self,
        nome: &str,
        binario: &str,
        exe: &str,
        args: &str,
        jogo: Option<String>,
    ) -> Programa {
        if binario == "java" && args.to_lowercase().contains("minecraft") {
            let lancador = DO_MINECRAFT.iter().find_map(|l| self.atalho(l));
            return Programa {
                nome: "Minecraft".into(),
                icone: lancador
                    .and_then(|a| self.icone(&a.icone))
                    .or_else(|| self.icone("applications-games")),
            };
        }
        let generico = NOMES_VAZIOS.contains(&chave(nome).as_str())
            || nome.starts_with("ALSA plug-in")
            || nome == binario;
        let eh_do_sistema = |b: &str| {
            b.is_empty() || atividade::EXECUTORES_GENERICOS.contains(&b.to_lowercase().as_str())
        };
        let mut nomes = Vec::new();
        if !eh_do_sistema(binario) {
            nomes.push(binario);
        }
        // "/opt/discord-phoenix/…/discord_media": the folder has the name.
        if !base(exe).starts_with("electron")
            && ["/opt/", "/usr/lib/", "/usr/share/"]
                .iter()
                .any(|r| exe.starts_with(r))
        {
            nomes.extend(
                exe.split('/')
                    .rev()
                    .skip(1)
                    .filter(|p| !["", "usr", "opt", "lib", "lib64", "share", "bin"].contains(p)),
            );
        }
        if !generico {
            nomes.push(nome);
        }
        if let Some(a) = nomes.iter().find_map(|n| self.atalho(n)) {
            return self.do_atalho(a);
        }
        let windows = binario.to_lowercase().ends_with(".exe");
        if windows {
            // Lutris, Heroic and the like: the shortcut has the .exe in it.
            let alvo = binario.to_lowercase();
            if let Some(a) = self.atalhos.iter().find(|a| {
                a.exec
                    .match_indices(&alvo)
                    .any(|(i, _)| a.exec[..i].ends_with(['/', '\\']))
            }) {
                return self.do_atalho(a);
            }
        }
        let icone = if windows || jogo.is_some() {
            self.icone("applications-games")
        } else {
            self.icone(binario)
        };
        let nome = jogo.unwrap_or_else(|| {
            let cru = if generico && !binario.is_empty() {
                &binario[..binario.len() - if windows { 4 } else { 0 }]
            } else {
                nome
            };
            let mut letras = cru.chars();
            letras
                .next()
                .map(|l| l.to_uppercase().chain(letras).collect())
                .unwrap_or_default()
        });
        Programa { nome, icone }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn instalados() -> Instalados {
        let a = |id: &str, corpo: &str| {
            le_atalho(
                id,
                &format!("[Desktop Entry]\n{corpo}\n[Desktop Action x]\nName=Outro\n"),
            )
            .unwrap()
        };
        Instalados {
            atalhos: vec![
                a("brave-browser", "Name=Brave\nIcon=b\nExec=/x/brave-bin %U"),
                a(
                    "discord-phoenix",
                    "Name=Discord Phoenix\nIcon=d\nExec=discord-phoenix %u",
                ),
                a(
                    "com.spotify.Client",
                    "Name=Spotify\nIcon=s\nExec=/usr/bin/flatpak run --command=spotify com.spotify.Client",
                ),
                a("vesktop", "Name=Vesktop\nIcon=v\nExec=env A=1 vesktop %U"),
                a(
                    "jogo-lutris",
                    "Name=Trackmania\nIcon=t\nExec=lutris \"/j/TmForever.exe\"",
                ),
                a(
                    "org.prismlauncher.PrismLauncher",
                    "Name=Prism\nIcon=p\nExec=prismlauncher",
                ),
            ],
            temas: Vec::new(),
            fora_da_steam: HashMap::new(),
        }
    }

    #[test]
    fn real_names_from_what_pipewire_says() {
        let i = instalados();
        let n = |nome: &str, bin: &str, exe: &str, args: &str| {
            i.pelos_nomes(nome, bin, exe, args, None).nome
        };
        assert_eq!(n("Brave", "brave", "/opt/brave-bin/brave", ""), "Brave");
        assert_eq!(
            n("Chromium", "vesktop", "/usr/lib/electron43/electron", ""),
            "Vesktop"
        );
        assert_eq!(n("spotify", "spotify", "", ""), "Spotify");
        let fenix = "/opt/discord-phoenix/lib/discord-phoenix/discord_media";
        assert_eq!(
            n("WEBRTC VoiceEngine", "discord_media", fenix, ""),
            "Discord Phoenix"
        );
        assert_eq!(n("TmForever.exe", "TmForever.exe", "", ""), "Trackmania");
        let mine = "java\0-cp\0net.minecraft.client.main.Main";
        assert_eq!(n("ALSA plug-in [java]", "java", "", mine), "Minecraft");
        // Nothing installed by that name: the best that is known, capitalized.
        assert_eq!(n("Jogo Tal.exe", "Jogo Tal.exe", "", ""), "Jogo Tal");
        assert_eq!(n("Chromium", "coisa", "", ""), "Coisa");
        assert_eq!(n("Rádio", "gst-launch-1.0", "", ""), "Rádio");
        assert_eq!(n("", "", "", ""), "");
    }

    #[test]
    fn shortcuts_without_an_icon_do_not_count() {
        let t = "[Desktop Entry]\nName=Game 83\nExec=/usr/lib/jvm/bin/java %u";
        assert!(le_atalho("discord-83", t).is_none());
    }

    /// cargo test real_programs -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_programs() {
        let i = Instalados::carrega();
        println!("{} atalhos, temas {:?}", i.atalhos.len(), i.temas);
        for p in std::fs::read_dir("/proc").unwrap().flatten() {
            let Ok(pid) = p.file_name().to_string_lossy().parse::<u32>() else {
                continue;
            };
            let Ok(exe) = std::fs::read_link(p.path().join("exe")) else {
                continue;
            };
            let b = base(&exe.to_string_lossy()).to_string();
            println!("{b}: {:?}", i.identifica(&b, &b, pid));
        }
        for id in ["105600", "1030300", "1281930"] {
            println!(
                "{id}: {:?}",
                i.da_steam(format!("SteamAppId={id}\0").as_bytes())
            );
        }
        for n in [
            "discord_media",
            "spotify",
            "osu!",
            "vesktop",
            "firefox",
            "mpv",
            "steam",
            "code",
        ] {
            println!("{n}: {:?}", i.pelos_nomes("Chromium", n, "", "", None));
        }
    }
}
