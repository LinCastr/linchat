//! Cores e estilos. Nenhuma cor solta fora daqui: toda tela pega de `Cores`,
//! que é o que o wallust vai preencher depois (um arquivo gerado por template
//! → `Cores`). Mesma regra da v1, que aprendeu do jeito difícil que hex solto
//! numa regra faz aquele pedaço parar de trocar de tema em silêncio.
//!
//! Direção visual: sóbrio, denso, hierarquia pelo texto.
//! Um destaque por tela, só no que está ligado ou é a ação principal. Nada de
//! gradiente, brilho ou sombra colorida. Borda fina e neutra, raio pequeno.

use std::path::PathBuf;
use std::sync::RwLock;

use iced::border::Radius;
use iced::widget::{button, container, scrollable, slider, svg, text_input};
use iced::{Background, Border, Color, Shadow, Theme};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cores {
    /// Fundo da área principal (chat, conteúdo).
    pub fundo: Color,
    /// Barras laterais e cabeçalho: um degrau abaixo do fundo.
    pub lateral: Color,
    /// Campo de texto, item em foco, hover.
    pub elevado: Color,
    /// Linhas divisórias e contorno de campo.
    pub borda: Color,
    pub texto: Color,
    /// Rótulos, horários, informação de apoio.
    pub texto_fraco: Color,
    pub destaque: Color,
    /// Texto em cima do destaque (escolhido por contraste, não por gosto).
    pub sobre_destaque: Color,
    pub perigo: Color,
    pub sucesso: Color,
    /// Palco da chamada e fundo da janela: o degrau mais fundo (`--bg-0`).
    pub palco: Color,
    /// Hover forte e botões neutros: um degrau acima do elevado (`--bg-4`).
    pub forte: Color,
    /// Texto secundário legível (`--fg-2`); `texto_fraco` é o terciário (`--fg-3`).
    pub texto_medio: Color,
    /// Aviso e ausente (`--amber`).
    pub alerta: Color,
    /// Verde de ação (entrar na chamada, atender) (`--green-hi`).
    pub sucesso_forte: Color,
}

impl Cores {
    /// The danger colour for text and icons: the button's red is too dark to
    /// read on dark backgrounds.
    pub fn perigo_texto(&self) -> Color {
        if luminancia(self.fundo) < 0.2 {
            mistura(self.perigo, Color::from_rgb(1.0, 0.72, 0.68), 0.45)
        } else {
            self.perigo
        }
    }
}

pub const fn rgb(hex: u32) -> Color {
    Color {
        r: ((hex >> 16) & 0xff) as f32 / 255.0,
        g: ((hex >> 8) & 0xff) as f32 / 255.0,
        b: (hex & 0xff) as f32 / 255.0,
        a: 1.0,
    }
}

/// Converte string hexadecimal (#RRGGBB ou RRGGBB) para Color do Iced.
pub fn parse_hex(hex: &str) -> Option<Color> {
    let limpo = hex.trim().trim_start_matches('#');
    if limpo.len() != 6 {
        return None;
    }
    let val = u32::from_str_radix(limpo, 16).ok()?;
    Some(rgb(val))
}

/// Luminância relativa perceptual aproximada (padrão WCAG).
pub fn luminancia(c: Color) -> f32 {
    0.299 * c.r + 0.587 * c.g + 0.114 * c.b
}

/// Retorna cor de texto de alto contraste (preto ou quase branco) para sobrepor uma cor de fundo.
pub fn sobre_contraste(c: Color) -> Color {
    if luminancia(c) > 0.55 {
        rgb(0x0f1115)
    } else {
        rgb(0xf8f8f2)
    }
}

// --- Paletas da v1 e predefinições ---

/// Default theme: the colors of Discord's dark theme, measured on screenshots
/// (`refs/discord/22` to `27`), not guessed.
pub const PADRAO: Cores = Cores {
    fundo: rgb(0x1a1a1e),
    lateral: rgb(0x121214),
    elevado: rgb(0x242429),
    borda: rgb(0x28282d),
    texto: rgb(0xefeff1),
    texto_fraco: rgb(0x919197),
    destaque: rgb(0x5865f2),
    sobre_destaque: rgb(0xffffff),
    perigo: rgb(0xd22d39),
    sucesso: rgb(0x45a366),
    palco: rgb(0x000000),
    forte: rgb(0x323237),
    texto_medio: rgb(0xabacb2),
    alerta: rgb(0xf0b232),
    sucesso_forte: rgb(0x5eb479),
};

/// Grafite: o padrão antigo, cinza-azulado com azul contido de destaque.
pub const GRAFITE: Cores = Cores {
    fundo: rgb(0x232429),
    lateral: rgb(0x1c1d22),
    elevado: rgb(0x2c2e35),
    borda: rgb(0x30323a),
    texto: rgb(0xe6e7ec),
    texto_fraco: rgb(0x9ca0b2),
    destaque: rgb(0x6f86f0),
    sobre_destaque: rgb(0xffffff),
    perigo: rgb(0xe0434b),
    sucesso: rgb(0x2fa863),
    palco: rgb(0x15161a),
    forte: rgb(0x373a43),
    texto_medio: rgb(0xa9acb8),
    alerta: rgb(0xe2a336),
    sucesso_forte: rgb(0x3cc476),
};

/// Paleta Nord clássica (tons árticos sóbrios).
pub const NORD: Cores = Cores {
    fundo: rgb(0x2e3440),
    lateral: rgb(0x242933),
    elevado: rgb(0x3b4252),
    borda: rgb(0x434c5e),
    texto: rgb(0xeceff4),
    texto_fraco: rgb(0xd8dee9),
    destaque: rgb(0x88c0d0),
    sobre_destaque: rgb(0x242933),
    perigo: rgb(0xbf616a),
    sucesso: rgb(0xa3be8c),
    palco: rgb(0x191d24),
    forte: rgb(0x494f5e),
    texto_medio: rgb(0xe2e6ee),
    alerta: rgb(0xe2a336),
    sucesso_forte: rgb(0xb1c89d),
};

/// Paleta Drácula (tons roxos e escuros com destaques vibrantes).
pub const DRACULA: Cores = Cores {
    fundo: rgb(0x282a36),
    lateral: rgb(0x21222c),
    elevado: rgb(0x343746),
    borda: rgb(0x44475a),
    texto: rgb(0xf8f8f2),
    texto_fraco: rgb(0x929dc2),
    destaque: rgb(0xbd93f9),
    sobre_destaque: rgb(0x21222c),
    perigo: rgb(0xff5555),
    sucesso: rgb(0x50fa7b),
    palco: rgb(0x17181f),
    forte: rgb(0x424553),
    texto_medio: rgb(0xadb5cb),
    alerta: rgb(0xe2a336),
    sucesso_forte: rgb(0x6afb8f),
};

/// Paleta Tokyo Night.
pub const TOKYO_NIGHT: Cores = Cores {
    fundo: rgb(0x1a1b26),
    lateral: rgb(0x16161e),
    elevado: rgb(0x24283b),
    borda: rgb(0x414868),
    texto: rgb(0xc0caf5),
    texto_fraco: rgb(0x8690b6),
    destaque: rgb(0x7aa2f7),
    sobre_destaque: rgb(0x15161e),
    perigo: rgb(0xf7768e),
    sucesso: rgb(0x9ece6a),
    palco: rgb(0x0f0f15),
    forte: rgb(0x333749),
    texto_medio: rgb(0x8b94bf),
    alerta: rgb(0xe2a336),
    sucesso_forte: rgb(0xadd580),
};

/// Paleta Catppuccin Mocha.
pub const CATPPUCCIN: Cores = Cores {
    fundo: rgb(0x1e1e2e),
    lateral: rgb(0x181825),
    elevado: rgb(0x313244),
    borda: rgb(0x45475a),
    texto: rgb(0xcdd6f4),
    texto_fraco: rgb(0xa6adc8),
    destaque: rgb(0xcba6f7),
    sobre_destaque: rgb(0x11111b),
    perigo: rgb(0xf38ba8),
    sucesso: rgb(0xa6e3a1),
    palco: rgb(0x11111a),
    forte: rgb(0x3f4051),
    texto_medio: rgb(0xbac2de),
    alerta: rgb(0xe2a336),
    sucesso_forte: rgb(0xb3e7af),
};

/// Paleta Gruvbox Dark.
pub const GRUVBOX: Cores = Cores {
    fundo: rgb(0x282828),
    lateral: rgb(0x1d2021),
    elevado: rgb(0x3c3836),
    borda: rgb(0x504945),
    texto: rgb(0xebdbb2),
    texto_fraco: rgb(0xa89984),
    destaque: rgb(0xfabd2f),
    sobre_destaque: rgb(0x282828),
    perigo: rgb(0xfb4934),
    sucesso: rgb(0xb8bb26),
    palco: rgb(0x141617),
    forte: rgb(0x4a4644),
    texto_medio: rgb(0xcaba9b),
    alerta: rgb(0xe2a336),
    sucesso_forte: rgb(0xc3c547),
};

/// Paleta One Dark.
pub const ONE_DARK: Cores = Cores {
    fundo: rgb(0x282c34),
    lateral: rgb(0x21252b),
    elevado: rgb(0x353b45),
    borda: rgb(0x3e4451),
    texto: rgb(0xabb2bf),
    texto_fraco: rgb(0x8890a2),
    destaque: rgb(0x61afef),
    sobre_destaque: rgb(0x21252b),
    perigo: rgb(0xe06c75),
    sucesso: rgb(0x98c379),
    palco: rgb(0x171a1e),
    forte: rgb(0x434952),
    texto_medio: rgb(0x848a98),
    alerta: rgb(0xe2a336),
    sucesso_forte: rgb(0xa7cc8d),
};

/// Paleta Meia-noite (escuro profundo).
pub const MEIA_NOITE: Cores = Cores {
    fundo: rgb(0x0d0f12),
    lateral: rgb(0x08090b),
    elevado: rgb(0x16191f),
    borda: rgb(0x232730),
    texto: rgb(0xdce1eb),
    texto_fraco: rgb(0x9aa2b4),
    destaque: rgb(0x6a86b8),
    sobre_destaque: rgb(0x08090b),
    perigo: rgb(0xe05561),
    sucesso: rgb(0x4ec990),
    palco: rgb(0x060608),
    forte: rgb(0x26292f),
    texto_medio: rgb(0xa9b0be),
    alerta: rgb(0xe2a336),
    sucesso_forte: rgb(0x69d1a1),
};

/// Paleta Café (tons quentes terrosos).
pub const CAFE: Cores = Cores {
    fundo: rgb(0x241c15),
    lateral: rgb(0x1a140f),
    elevado: rgb(0x33271e),
    borda: rgb(0x4a3a2d),
    texto: rgb(0xede0d4),
    texto_fraco: rgb(0xb5a392),
    destaque: rgb(0xd9a05b),
    sobre_destaque: rgb(0x1a140f),
    perigo: rgb(0xe05a47),
    sucesso: rgb(0x8cb369),
    palco: rgb(0x120e0a),
    forte: rgb(0x41362e),
    texto_medio: rgb(0xc4b5a6),
    alerta: rgb(0xe2a336),
    sucesso_forte: rgb(0x9dbe80),
};

/// Paleta Clara (fundo claro sóbrio e legível).
pub const CLARO: Cores = Cores {
    fundo: rgb(0xf2f3f7),
    lateral: rgb(0xe5e7eb),
    elevado: rgb(0xffffff),
    borda: rgb(0xd1d5db),
    texto: rgb(0x1f2937),
    texto_fraco: rgb(0x6b7280),
    destaque: rgb(0x3d5afe),
    sobre_destaque: rgb(0xffffff),
    perigo: rgb(0xef4444),
    sucesso: rgb(0x10b981),
    palco: rgb(0xd7d9dd),
    forte: rgb(0xdde1e8),
    texto_medio: rgb(0x454e5c),
    alerta: rgb(0xe2a336),
    sucesso_forte: rgb(0x0b8f62),
};

// --- Wallust Parser e integração dinâmica ---

/// Tenta carregar e montar as cores a partir dos arquivos de cache e configuração do Wallust.
pub fn extrai_cores_wallust() -> Option<Cores> {
    let home = std::env::var("HOME").ok().map(PathBuf::from)?;

    // 1. Tentar ler JSON gerado pelo template (~/.cache/wallust/colors-quickshell.json ou colors.json)
    let json_caminhos = [
        home.join(".cache/wallust/colors-quickshell.json"),
        home.join(".cache/wallust/colors.json"),
        home.join(".cache/wallust/nui.json"),
    ];

    for caminho in json_caminhos {
        if let Ok(conteudo) = std::fs::read_to_string(&caminho)
            && let Ok(v) = serde_json::from_str::<serde_json::Value>(&conteudo)
        {
            let bg = v
                .get("background")
                .and_then(|s| s.as_str())
                .and_then(parse_hex);
            let fg = v
                .get("foreground")
                .and_then(|s| s.as_str())
                .and_then(parse_hex);
            let cor4 = v.get("color4").and_then(|s| s.as_str()).and_then(parse_hex);
            let cor1 = v.get("color1").and_then(|s| s.as_str()).and_then(parse_hex);
            let cor2 = v.get("color2").and_then(|s| s.as_str()).and_then(parse_hex);

            if let (Some(bg), Some(fg)) = (bg, fg) {
                let destaque = cor4.unwrap_or(rgb(0x7f9cf5));
                return Some(constroi_paleta_base(bg, fg, destaque, cor1, cor2));
            }
        }
    }

    // 2. Tentar ler de ~/.config/hypr/colors.conf (variáveis do Wallust)
    let hypr_colors = home.join(".config/hypr/colors.conf");
    if let Ok(conteudo) = std::fs::read_to_string(&hypr_colors) {
        let mut bg = None;
        let mut fg = None;
        let mut accent = None;

        for linha in conteudo.lines() {
            let l = linha.trim();
            if let Some(resto) = l.strip_prefix("$wallust_background = ") {
                bg = parse_hex(resto);
            } else if let Some(resto) = l.strip_prefix("$wallust_foreground = ") {
                fg = parse_hex(resto);
            } else if let Some(resto) = l.strip_prefix("$wallust_accent1 = ") {
                accent = parse_hex(resto);
            }
        }

        if let (Some(bg), Some(fg)) = (bg, fg) {
            let destaque = accent.unwrap_or(rgb(0x7f9cf5));
            return Some(constroi_paleta_base(bg, fg, destaque, None, None));
        }
    }

    // 3. Tentar ler de ~/.config/kitty/colors-wallust.conf
    let kitty_colors = home.join(".config/kitty/colors-wallust.conf");
    if let Ok(conteudo) = std::fs::read_to_string(&kitty_colors) {
        let mut bg = None;
        let mut fg = None;
        let mut c4 = None;
        let mut c1 = None;
        let mut c2 = None;

        for linha in conteudo.lines() {
            let l = linha.trim();
            if let Some(resto) = l.strip_prefix("background ") {
                bg = parse_hex(resto);
            } else if let Some(resto) = l.strip_prefix("foreground ") {
                fg = parse_hex(resto);
            } else if let Some(resto) = l.strip_prefix("color4 ") {
                c4 = parse_hex(resto);
            } else if let Some(resto) = l.strip_prefix("color1 ") {
                c1 = parse_hex(resto);
            } else if let Some(resto) = l.strip_prefix("color2 ") {
                c2 = parse_hex(resto);
            }
        }

        if let (Some(bg), Some(fg)) = (bg, fg) {
            let destaque = c4.unwrap_or(rgb(0x7f9cf5));
            return Some(constroi_paleta_base(bg, fg, destaque, c1, c2));
        }
    }

    None
}

/// Constrói um conjunto coeso de cores a partir de um fundo, texto e destaque básicos.
pub fn constroi_paleta_base(
    bg: Color,
    fg: Color,
    destaque: Color,
    perigo_opt: Option<Color>,
    sucesso_opt: Option<Color>,
) -> Cores {
    let escuro = luminancia(bg) < 0.5;
    let lateral = if escuro {
        mistura(bg, Color::BLACK, 0.25)
    } else {
        mistura(bg, Color::BLACK, 0.06)
    };
    let elevado = if escuro {
        mistura(bg, Color::WHITE, 0.08)
    } else {
        mistura(bg, Color::WHITE, 0.25)
    };
    let borda = if escuro {
        mistura(bg, Color::WHITE, 0.16)
    } else {
        mistura(bg, Color::BLACK, 0.15)
    };
    let texto_fraco = mistura(fg, bg, 0.45);
    let sobre_destaque = sobre_contraste(destaque);
    let perigo = perigo_opt.unwrap_or(rgb(0xe5686b));
    let sucesso = sucesso_opt.unwrap_or(rgb(0x5fbf8f));

    Cores {
        fundo: bg,
        lateral,
        elevado,
        borda,
        texto: fg,
        texto_fraco,
        destaque,
        sobre_destaque,
        perigo,
        sucesso,
        palco: if escuro {
            mistura(bg, Color::BLACK, 0.40)
        } else {
            mistura(bg, Color::BLACK, 0.10)
        },
        forte: if escuro {
            mistura(bg, Color::WHITE, 0.14)
        } else {
            mistura(bg, Color::BLACK, 0.20)
        },
        texto_medio: mistura(fg, bg, 0.25),
        alerta: rgb(0xe2a336),
        sucesso_forte: mistura(sucesso, Color::WHITE, 0.15),
    }
}

/// Verifica se há arquivos de cores do Wallust disponíveis para leitura.
pub fn wallust_disponivel() -> bool {
    extrai_cores_wallust().is_some()
}

// --- Estado Global e Controle de Tema ---

static TEMA_ATUAL: RwLock<Cores> = RwLock::new(PADRAO);
static ID_TEMA_ATUAL: RwLock<String> = RwLock::new(String::new());

pub fn cores() -> Cores {
    *TEMA_ATUAL.read().unwrap_or_else(|p| p.into_inner())
}

pub fn tema_atual_id() -> String {
    let id = ID_TEMA_ATUAL.read().unwrap_or_else(|p| p.into_inner());
    if id.is_empty() {
        "padrao".to_string()
    } else {
        id.clone()
    }
}

pub fn define_tema(id: &str) -> bool {
    let novas_cores = match id {
        "wallust" => extrai_cores_wallust().unwrap_or(PADRAO),
        "padrao" => PADRAO,
        "grafite" => GRAFITE,
        "nord" => NORD,
        "dracula" => DRACULA,
        "tokyo-night" => TOKYO_NIGHT,
        "catppuccin" => CATPPUCCIN,
        "gruvbox" => GRUVBOX,
        "one-dark" => ONE_DARK,
        "meia-noite" => MEIA_NOITE,
        "cafe" => CAFE,
        "claro" => CLARO,
        _ => return false,
    };

    if let Ok(mut t) = TEMA_ATUAL.write() {
        *t = novas_cores;
    }
    if let Ok(mut i) = ID_TEMA_ATUAL.write() {
        *i = id.to_string();
    }
    true
}

/// Recarrega as cores do Wallust se o tema ativo for Wallust.
pub fn recarrega_wallust() -> bool {
    if tema_atual_id() == "wallust"
        && let Some(cores) = extrai_cores_wallust()
    {
        if let Ok(mut t) = TEMA_ATUAL.write() {
            *t = cores;
        }
        return true;
    }
    false
}

// --- Informações de Temas para UI ---

#[derive(Debug, Clone, PartialEq)]
pub struct InfoTema {
    pub id: String,
    pub nome: String,
    pub cores: Cores, // fundo, lateral/elevado, destaque
    pub eh_wallust: bool,
}

pub fn lista_temas() -> Vec<InfoTema> {
    let mut lista = Vec::new();

    if let Some(w) = extrai_cores_wallust() {
        lista.push(InfoTema {
            id: "wallust".to_string(),
            nome: "Wallust (Sistema)".to_string(),
            cores: w,
            eh_wallust: true,
        });
    }

    let fixos = [
        ("padrao", "Escuro (padrão)", PADRAO),
        ("grafite", "Grafite", GRAFITE),
        ("nord", "Nord", NORD),
        ("dracula", "Drácula", DRACULA),
        ("tokyo-night", "Tokyo Night", TOKYO_NIGHT),
        ("catppuccin", "Catppuccin Mocha", CATPPUCCIN),
        ("gruvbox", "Gruvbox Dark", GRUVBOX),
        ("one-dark", "One Dark", ONE_DARK),
        ("meia-noite", "Meia-noite", MEIA_NOITE),
        ("cafe", "Café", CAFE),
        ("claro", "Claro", CLARO),
    ];

    for (id, nome, c) in fixos {
        lista.push(InfoTema {
            id: id.to_string(),
            nome: nome.to_string(),
            cores: c,
            eh_wallust: false,
        });
    }

    lista
}

// --- Persistência em disco (~/.config/linchat/tema.json) ---

use crate::ui::layout::Densidade;

fn padrao_tema() -> String {
    "padrao".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigAparencia {
    #[serde(default = "padrao_tema")]
    pub tema: String,
    #[serde(default)]
    pub densidade: Densidade,
    /// 0 in files from before the Discord colors became the default.
    #[serde(default)]
    pub versao: u8,
}

impl Default for ConfigAparencia {
    fn default() -> Self {
        Self {
            tema: "padrao".to_string(),
            densidade: Densidade::Confortavel,
            versao: 1,
        }
    }
}

/// "Grafite" used to be the default and was written to the file even when the
/// person had never picked a theme: those move to the new default, once.
fn migra(mut cfg: ConfigAparencia) -> ConfigAparencia {
    if cfg.versao == 0 {
        cfg.versao = 1;
        if cfg.tema == "grafite" {
            cfg.tema = padrao_tema();
        }
    }
    cfg
}

fn arquivo_tema() -> Option<PathBuf> {
    let dir = directories::ProjectDirs::from("", "", "linchat")?;
    let arq = dir.config_dir().join("tema.json");
    if let Some(parent) = arq.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    Some(arq)
}

pub fn salva_aparencia(tema_id: &str, densidade: Densidade) {
    let Some(caminho) = arquivo_tema() else {
        return;
    };
    let cfg = ConfigAparencia {
        tema: tema_id.to_string(),
        densidade,
        versao: 1,
    };
    if let Ok(json) = serde_json::to_string_pretty(&cfg) {
        let _ = std::fs::write(caminho, json);
    }
}

pub fn salva_tema(id: &str) {
    let mut cfg = carrega_aparencia_salva();
    cfg.tema = id.to_string();
    if let Some(caminho) = arquivo_tema()
        && let Ok(json) = serde_json::to_string_pretty(&cfg)
    {
        let _ = std::fs::write(caminho, json);
    }
}

pub fn carrega_aparencia_salva() -> ConfigAparencia {
    if let Some(caminho) = arquivo_tema()
        && let Ok(conteudo) = std::fs::read_to_string(caminho)
        && let Ok(cfg) = serde_json::from_str::<ConfigAparencia>(&conteudo)
    {
        migra(cfg)
    } else {
        ConfigAparencia::default()
    }
}

pub fn carrega_tema_salvo() {
    let cfg = carrega_aparencia_salva();
    if !define_tema(&cfg.tema) {
        define_tema("padrao");
    }
}

pub fn tema_iced() -> Theme {
    let c = cores();
    Theme::custom(
        "Linchat",
        iced::theme::Palette {
            background: c.fundo,
            text: c.texto,
            primary: c.destaque,
            success: c.sucesso,
            warning: c.destaque,
            danger: c.perigo,
        },
    )
}

/// Fonte do app: Figtree, embutida (licença OFL em `assets/fonts`).
pub const FONTE: iced::Font = iced::Font::with_name("Figtree");
pub const ARQUIVOS_DA_FONTE: [&[u8]; 6] = [
    include_bytes!("../assets/fonts/Figtree-Regular.ttf"),
    include_bytes!("../assets/fonts/Figtree-Medium.ttf"),
    include_bytes!("../assets/fonts/Figtree-SemiBold.ttf"),
    include_bytes!("../assets/fonts/Figtree-Bold.ttf"),
    include_bytes!("../assets/fonts/Figtree-Italic.ttf"),
    include_bytes!("../assets/fonts/Figtree-BoldItalic.ttf"),
];
/// Emoji sempre com a Noto Color Emoji: no fallback automático a DejaVu Sans
/// e a Font Awesome vêm antes e desenham boa parte dos emojis só em contorno.
pub const FONTE_EMOJI: iced::Font = iced::Font::with_name("Noto Color Emoji");

/// Caractere que pertence a um emoji (inclui junção, seletor de variação,
/// tom de pele e keycap, para não quebrar a sequência no meio).
pub fn eh_emoji(c: char) -> bool {
    matches!(c as u32,
        0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2300..=0x23FF | 0x2B00..=0x2BFF
        | 0x200D | 0xFE0F | 0x20E3 | 0xE0020..=0xE007F | 0x3030 | 0x303D | 0x3297 | 0x3299
        | 0x00A9 | 0x00AE | 0x203C | 0x2049 | 0x2122 | 0x2139 | 0x2194..=0x21AA)
}

/// Divide o texto em trechos `(é_emoji, trecho)`, na ordem.
pub fn trechos_de_emoji(s: &str) -> Vec<(bool, &str)> {
    let mut out: Vec<(bool, &str)> = Vec::new();
    let mut ini = 0;
    let mut atual: Option<bool> = None;
    for (i, c) in s.char_indices() {
        let e = eh_emoji(c);
        if atual.is_some_and(|a| a != e) {
            out.push((atual.unwrap_or(false), &s[ini..i]));
            ini = i;
        }
        atual = Some(e);
    }
    if ini < s.len() {
        out.push((atual.unwrap_or(false), &s[ini..]));
    }
    out
}

/// Raios do protótipo: 6px em botões e campos, 8px em cartões e janelas.
pub const RAIO: f32 = 8.0;
pub const RAIO_GRANDE: f32 = 12.0;

/// 16 px in the chat, like Discord; 12 px in the small labels.
pub const TEXTO_CHAT: f32 = 16.0;
pub const TEXTO_ROTULO: f32 = 12.0;

fn borda(cor: Color, raio: f32) -> Border {
    Border {
        color: cor,
        width: 1.0,
        radius: Radius::from(raio),
    }
}

/// Shadow that lifts a popup or window off the page (there is no outline).
pub fn sombra() -> Shadow {
    let escuro = luminancia(cores().fundo) < 0.5;
    Shadow {
        color: Color::from_rgba(0.0, 0.0, 0.0, if escuro { 0.5 } else { 0.18 }),
        offset: iced::Vector::new(0.0, 8.0),
        blur_radius: 24.0,
    }
}

/// Translucent `cor` that, over `base`, looks like `quanto` of it. The GPU
/// blends in linear light, where a light color at 10% over a dark page reads
/// closer to 35%; this finds the alpha that gives the intended result.
pub fn veu_sobre(base: Color, cor: Color, quanto: f32) -> Color {
    let linear = |c: Color| {
        let f = |v: f32| v.powf(2.2);
        0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
    };
    let (b, c) = (linear(base), linear(cor));
    let a = if (c - b).abs() < 0.001 {
        quanto
    } else {
        (linear(mistura(base, cor, quanto)) - b) / (c - b)
    };
    Color {
        a: a.clamp(0.0, 1.0),
        ..cor
    }
}

/// `veu_sobre` the page background, which popups and columns are close to.
pub fn veu(cor: Color, quanto: f32) -> Color {
    veu_sobre(cores().fundo, cor, quanto)
}

/// Moves a fill one step towards the text color: lighter on dark themes,
/// darker on light ones, so every hover reads on every theme.
pub fn realca(fundo: Color, quanto: f32) -> Color {
    mistura(fundo, cores().texto, quanto)
}

fn sem_borda(raio: f32) -> Border {
    Border {
        color: Color::TRANSPARENT,
        width: 0.0,
        radius: Radius::from(raio),
    }
}

/// Nome de quem escreveu: mais forte que o texto da mensagem (branco no
/// tema escuro, quase preto no claro).
pub fn texto_forte() -> Color {
    let c = cores();
    if luminancia(c.fundo) < 0.5 {
        mistura(c.texto, Color::WHITE, 0.7)
    } else {
        mistura(c.texto, Color::BLACK, 0.5)
    }
}

/// Link no texto: o destaque clareado no tema escuro (o azul puro do
/// destaque some sobre o fundo quase preto), escurecido no claro.
pub fn cor_link() -> Color {
    let c = cores();
    if luminancia(c.fundo) < 0.5 {
        mistura(c.destaque, Color::WHITE, 0.3)
    } else {
        mistura(c.destaque, Color::BLACK, 0.1)
    }
}

/// Names and rows: heavier than the text, lighter than a title.
pub fn media() -> iced::Font {
    iced::Font {
        weight: iced::font::Weight::Medium,
        ..FONTE
    }
}

/// `@name` in a text.
pub fn cor_mencao() -> Color {
    let c = cores();
    if luminancia(c.fundo) < 0.5 {
        mistura(c.destaque, Color::WHITE, 0.5)
    } else {
        mistura(c.destaque, Color::BLACK, 0.15)
    }
}

pub fn fundo_mencao(hover: bool) -> Color {
    let c = cores();
    mistura(c.fundo, c.destaque, if hover { 0.65 } else { 0.28 })
}

/// Horário e informação de rodapé: um pouco abaixo do `texto_fraco`.
pub fn texto_apagado() -> Color {
    let c = cores();
    mistura(c.texto_fraco, c.fundo, 0.2)
}

pub fn mistura(a: Color, b: Color, t: f32) -> Color {
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: 1.0,
    }
}

/// Cores de fundo dos avatares sem foto. Fixas e iguais em qualquer tema: a
/// mesma pessoa tem a mesma cor para todo mundo, e o branco por cima lê bem em
/// todas.
const CORES_DE_AVATAR: [Color; 8] = [
    rgb(0x5865c4),
    rgb(0x2f8f83),
    rgb(0xb5566b),
    rgb(0xa87a2a),
    rgb(0x7a5cc0),
    rgb(0x3b86b8),
    rgb(0x4f9a4f),
    rgb(0xb8643a),
];

/// Cor fixa do avatar para esta identidade (uid, ou nome quando não há uid).
pub fn cor_de_avatar(chave: &str) -> Color {
    let i = (crate::avatar::hash_texto(chave) % CORES_DE_AVATAR.len() as u64) as usize;
    CORES_DE_AVATAR[i]
}

// --- contêineres ------------------------------------------------------------

/// Cartão (barra, aviso) sobre a página: um degrau de fundo e canto redondo.
/// Para colunas de borda a borda use `painel_lateral_reto`.
pub fn painel_lateral(_: &Theme) -> container::Style {
    let c = cores();
    container::Style {
        background: Some(Background::Color(c.lateral)),
        text_color: Some(c.texto),
        border: sem_borda(RAIO_GRANDE),
        ..Default::default()
    }
}

/// Block one step above the window behind it.
pub fn painel_elevado(_: &Theme) -> container::Style {
    let c = cores();
    container::Style {
        background: Some(Background::Color(c.elevado)),
        text_color: Some(c.texto),
        border: sem_borda(RAIO),
        ..Default::default()
    }
}

/// [`painel_elevado`] with the big corners of a card.
pub fn painel_elevado_grande(t: &Theme) -> container::Style {
    container::Style {
        border: sem_borda(RAIO_GRANDE),
        ..painel_elevado(t)
    }
}

/// Coluna encostada nas bordas da janela (lista de conversas, membros).
pub fn painel_lateral_reto(_: &Theme) -> container::Style {
    let c = cores();
    container::Style {
        background: Some(Background::Color(c.lateral)),
        text_color: Some(c.texto),
        ..Default::default()
    }
}

/// Painel de membros / perfil à direita: um degrau entre a coluna de
/// conversas e o chat, para as camadas ficarem distintas mas próximas.
pub fn painel_membros(_: &Theme) -> container::Style {
    let c = cores();
    container::Style {
        background: Some(Background::Color(c.fundo)),
        text_color: Some(c.texto),
        ..Default::default()
    }
}

pub fn painel_principal(_: &Theme) -> container::Style {
    let c = cores();
    container::Style {
        background: Some(Background::Color(c.fundo)),
        text_color: Some(c.texto),
        ..Default::default()
    }
}

/// Popup or menu floating over the page: lighter than what is under it, with
/// a shadow instead of an outline.
pub fn flutuante(_: &Theme) -> container::Style {
    let c = cores();
    container::Style {
        background: Some(Background::Color(c.elevado)),
        text_color: Some(c.texto),
        border: sem_borda(RAIO_GRANDE),
        shadow: sombra(),
        ..Default::default()
    }
}

/// Recessed area inside a window (segmented buttons sit in it).
pub fn poco(_: &Theme) -> container::Style {
    let c = cores();
    container::Style {
        background: Some(Background::Color(Color {
            a: if luminancia(c.fundo) < 0.5 {
                0.28
            } else {
                0.08
            },
            ..Color::BLACK
        })),
        border: sem_borda(RAIO),
        ..Default::default()
    }
}

/// Balão de dica (tooltip).
pub fn dica(_: &Theme) -> container::Style {
    let c = cores();
    container::Style {
        background: Some(Background::Color(c.forte)),
        text_color: Some(texto_forte()),
        border: sem_borda(RAIO),
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.3),
            offset: iced::Vector::new(0.0, 4.0),
            blur_radius: 12.0,
        },
        ..Default::default()
    }
}

/// Linha fina de 1px usada como divisória.
pub fn divisoria(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(cores().borda)),
        ..Default::default()
    }
}

/// Destaque de mensagem de sussurro: fundo suave e borda lateral no tom de destaque.
pub fn destaque_sussurro(_: &Theme) -> container::Style {
    let c = cores();
    let cor_borda = mistura(c.destaque, Color::WHITE, 0.2);
    container::Style {
        background: Some(Background::Color(mistura(c.fundo, c.destaque, 0.08))),
        border: Border {
            color: cor_borda,
            width: 1.5,
            radius: Radius {
                top_left: RAIO,
                top_right: 0.0,
                bottom_right: 0.0,
                bottom_left: RAIO,
            },
        },
        ..Default::default()
    }
}

/// Moldura do vídeo de quem está apresentando.
pub fn moldura_video(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::BLACK)),
        border: sem_borda(RAIO),
        ..Default::default()
    }
}

/// Linha divisória de mensagens não lidas (estilo danger do Discord/v1).
pub fn linha_divisor_nao_lidas(_: &Theme) -> container::Style {
    let c = cores();
    container::Style {
        background: Some(Background::Color(c.perigo)),
        ..Default::default()
    }
}

// --- botões -----------------------------------------------------------------

/// A ação principal da tela. É o único lugar que pinta com o destaque.
pub fn botao_primario(_: &Theme, status: button::Status) -> button::Style {
    let c = cores();
    let fundo = match status {
        button::Status::Hovered => mistura(c.destaque, Color::BLACK, 0.14),
        button::Status::Pressed => mistura(c.destaque, Color::BLACK, 0.26),
        button::Status::Disabled => mistura(c.elevado, c.destaque, 0.25),
        button::Status::Active => c.destaque,
    };
    button::Style {
        background: Some(Background::Color(fundo)),
        text_color: if status == button::Status::Disabled {
            c.texto_fraco
        } else {
            c.sobre_destaque
        },
        border: sem_borda(RAIO),
        shadow: Shadow::default(),
        snap: true,
    }
}

/// Confirms something good: joining a call, saving.
pub fn botao_sucesso(_: &Theme, status: button::Status) -> button::Style {
    let verde = rgb(0x248046);
    button::Style {
        background: Some(Background::Color(match status {
            button::Status::Active => verde,
            button::Status::Hovered => mistura(verde, Color::BLACK, 0.16),
            button::Status::Pressed => mistura(verde, Color::BLACK, 0.28),
            button::Status::Disabled => mistura(cores().elevado, verde, 0.35),
        })),
        text_color: Color::WHITE,
        border: sem_borda(RAIO),
        shadow: Shadow::default(),
        snap: true,
    }
}

/// Text that acts as a button: only the color answers to the mouse.
pub fn botao_link(_: &Theme, status: button::Status) -> button::Style {
    let c = cores();
    button::Style {
        background: None,
        text_color: match status {
            button::Status::Active => c.texto_medio,
            button::Status::Disabled => c.texto_fraco,
            _ => c.texto,
        },
        border: sem_borda(RAIO),
        shadow: Shadow::default(),
        snap: true,
    }
}

/// Ação secundária: preenchido e neutro.
pub fn botao_secundario(_: &Theme, status: button::Status) -> button::Style {
    let c = cores();
    let fundo = match status {
        button::Status::Hovered => realca(c.forte, 0.10),
        button::Status::Pressed => realca(c.forte, 0.17),
        button::Status::Disabled => mistura(c.forte, c.fundo, 0.5),
        button::Status::Active => c.forte,
    };
    button::Style {
        background: Some(Background::Color(fundo)),
        text_color: if status == button::Status::Disabled {
            c.texto_fraco
        } else {
            c.texto
        },
        border: sem_borda(RAIO),
        shadow: Shadow::default(),
        snap: true,
    }
}

/// Item de lista (sala, pessoa): sem fundo até passar o mouse. Translucent, so
/// it reads on the page, on a popup and on a card alike.
pub fn item_de_lista(_: &Theme, status: button::Status) -> button::Style {
    let c = cores();
    let a = match status {
        button::Status::Hovered => 0.08,
        button::Status::Pressed => 0.14,
        _ => 0.0,
    };
    button::Style {
        background: (a > 0.0).then_some(Background::Color(veu(c.texto, a))),
        text_color: c.texto,
        border: sem_borda(RAIO),
        shadow: Shadow::default(),
        snap: true,
    }
}

/// Tab or section picker: plain text until hovered, filled when it is the one
/// on screen.
pub fn aba(ativa: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |t, status| {
        let mut e = item_de_lista(t, status);
        if ativa {
            e.background = Some(Background::Color(veu(cores().texto, 0.12)));
            e.text_color = texto_forte();
        } else if status == button::Status::Active {
            e.text_color = cores().texto_medio;
        }
        e
    }
}

/// `aba` whose fill is drawn below it by `efeitos::com_marca`.
pub fn aba_solta(ativa: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |t, status| {
        let mut e = aba(ativa)(t, status);
        if ativa {
            e.background = None;
        }
        e
    }
}

/// Botão sem fundo nem borda (área clicável). O `button::Style::default()`
/// do iced deixa o texto preto, ilegível nos temas escuros.
pub fn botao_transparente(_: &Theme, _: button::Status) -> button::Style {
    button::Style {
        background: None,
        text_color: cores().texto,
        border: sem_borda(RAIO),
        shadow: Shadow::default(),
        snap: true,
    }
}

/// Botão de ícone da barra de controles. `ligado` = estado que merece atenção
/// (mudo, ensurdecido, apresentando): é aí que a cor aparece, e só aí.
pub fn botao_icone(
    ligado: bool,
    perigoso: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let c = cores();
        let (cor, base) = if perigoso {
            (c.perigo, 0.16)
        } else if ligado {
            // Ligado é neutro (fundo mais claro, ícone branco): a cor de
            // destaque fica só para botão de ação e link.
            (c.texto, 0.12)
        } else {
            (c.texto, 0.0)
        };
        let a = match status {
            button::Status::Hovered => base + 0.10,
            button::Status::Pressed => base + 0.18,
            _ => base,
        };
        button::Style {
            background: (a > 0.0).then_some(Background::Color(veu(cor, a))),
            text_color: if perigoso {
                c.perigo
            } else if ligado {
                texto_forte()
            } else if status == button::Status::Hovered {
                c.texto
            } else {
                c.texto_fraco
            },
            border: sem_borda(RAIO),
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

// --- campos -----------------------------------------------------------------

pub fn campo(t: &Theme, status: text_input::Status) -> text_input::Style {
    let c = cores();
    let contorno = match status {
        text_input::Status::Focused { .. } => mistura(c.borda, c.destaque, 0.7),
        text_input::Status::Hovered => mistura(c.borda, c.texto_fraco, 0.3),
        _ => Color::TRANSPARENT,
    };
    text_input::Style {
        background: poco(t).background.unwrap_or(Background::Color(c.elevado)),
        border: borda(contorno, RAIO),
        icon: c.texto_fraco,
        placeholder: c.texto_fraco,
        value: c.texto,
        selection: mistura(c.elevado, c.destaque, 0.4),
    }
}

/// Field darker than the surface it is on, with a thin outline that turns blue
/// while typing.
pub fn campo_escuro(t: &Theme, status: text_input::Status) -> text_input::Style {
    let c = cores();
    let contorno = match status {
        text_input::Status::Focused { .. } => c.destaque,
        text_input::Status::Hovered => mistura(c.borda, c.texto_fraco, 0.35),
        _ => mistura(c.borda, c.texto_fraco, 0.1),
    };
    text_input::Style {
        background: Background::Color(mistura(c.fundo, c.lateral, 0.4)),
        border: borda(contorno, RAIO),
        ..campo(t, status)
    }
}

/// Search field of a bar: a light veil, and the accent around it in focus.
pub fn campo_da_barra(t: &Theme, status: text_input::Status) -> text_input::Style {
    let c = cores();
    let contorno = match status {
        text_input::Status::Focused { .. } => c.destaque,
        _ => Color::TRANSPARENT,
    };
    text_input::Style {
        background: Background::Color(veu(c.texto, 0.07)),
        border: borda(contorno, RAIO),
        ..campo(t, status)
    }
}

/// Campo de escrever mensagem: a camada mais clara, sem contorno em repouso
/// (só um contorno discreto com foco), como a caixa de mensagem do Discord.
pub fn campo_mensagem(t: &Theme, status: text_input::Status) -> text_input::Style {
    text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: sem_borda(0.0),
        ..campo(t, status)
    }
}

/// Checkbox: filled with the accent when on, an empty box that reacts to the
/// mouse when off.
pub fn caixa_de_marcar(
    _: &Theme,
    status: iced::widget::checkbox::Status,
) -> iced::widget::checkbox::Style {
    use iced::widget::checkbox::{Status, Style};
    let c = cores();
    let (marcada, hover, desligada) = match status {
        Status::Active { is_checked } => (is_checked, false, false),
        Status::Hovered { is_checked } => (is_checked, true, false),
        Status::Disabled { is_checked } => (is_checked, false, true),
    };
    let fundo = match (marcada, hover) {
        (true, false) => c.destaque,
        (true, true) => mistura(c.destaque, Color::BLACK, 0.14),
        (false, _) => Color::TRANSPARENT,
    };
    Style {
        background: Background::Color(fundo),
        icon_color: c.sobre_destaque,
        border: Border {
            color: if marcada {
                fundo
            } else {
                mistura(c.texto_fraco, c.texto, if hover { 1.0 } else { 0.0 })
            },
            width: 1.5,
            radius: Radius::from(5.0),
        },
        text_color: Some(if desligada { c.texto_fraco } else { c.texto }),
    }
}

/// Caixa de seleção (pick_list): fechada parece um campo; aberta, o menu
/// desce com cantos arredondados e a opção marcada em destaque.
pub fn lista_suspensa(
    _: &Theme,
    status: iced::widget::pick_list::Status,
) -> iced::widget::pick_list::Style {
    use iced::widget::pick_list::Status;
    let c = cores();
    let contorno = match status {
        Status::Opened { .. } => c.destaque,
        Status::Hovered => mistura(c.borda, c.texto_fraco, 0.4),
        Status::Active => Color::TRANSPARENT,
    };
    iced::widget::pick_list::Style {
        text_color: c.texto,
        placeholder_color: c.texto_fraco,
        handle_color: c.texto_fraco,
        background: Background::Color(c.forte),
        border: borda(contorno, RAIO),
    }
}

pub fn menu_suspenso(_: &Theme) -> iced::overlay::menu::Style {
    let c = cores();
    iced::overlay::menu::Style {
        background: Background::Color(c.forte),
        border: sem_borda(RAIO),
        text_color: c.texto,
        selected_text_color: texto_forte(),
        selected_background: Background::Color(realca(c.forte, 0.12)),
        shadow: sombra(),
    }
}

// --- rolagem ----------------------------------------------------------------

/// Barra de rolagem discreta: só o polegar, fino, sem trilho visível.
pub fn rolagem(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let c = cores();
    let mut s = scrollable::default(theme, status);
    // Quiet until the mouse is over the area.
    let polegar = match status {
        scrollable::Status::Active { .. } => c.forte,
        scrollable::Status::Hovered { .. } => mistura(c.forte, c.texto, 0.18),
        scrollable::Status::Dragged { .. } => mistura(c.forte, c.texto, 0.35),
    };
    for trilho in [&mut s.vertical_rail, &mut s.horizontal_rail] {
        trilho.background = None;
        trilho.border = sem_borda(3.0);
        trilho.scroller.border = sem_borda(3.0);
        trilho.scroller.background = Background::Color(polegar);
    }
    s
}

// --- ícones -----------------------------------------------------------------

pub fn icone_cor(cor: Color) -> impl Fn(&Theme, svg::Status) -> svg::Style {
    move |_, _| svg::Style { color: Some(cor) }
}

// --- sliders ----------------------------------------------------------------

pub fn estilo_slider(_theme: &Theme, status: slider::Status) -> slider::Style {
    let c = cores();
    let destaque = match status {
        slider::Status::Active => c.destaque,
        slider::Status::Hovered | slider::Status::Dragged => {
            mistura(c.destaque, Color::WHITE, 0.15)
        }
    };
    slider::Style {
        rail: slider::Rail {
            backgrounds: (Background::Color(destaque), Background::Color(c.forte)),
            width: 4.0,
            border: sem_borda(2.0),
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle {
                radius: if status == slider::Status::Active {
                    7.0
                } else {
                    8.5
                },
            },
            background: Background::Color(Color::WHITE),
            border_width: 1.0,
            border_color: mistura(c.forte, Color::BLACK, 0.12),
        },
    }
}

/// Ação de perigo/interrupção (ex: parar teste de microfone, sair de chamada).
pub fn botao_perigo(_: &Theme, status: button::Status) -> button::Style {
    let c = cores();
    let fundo = match status {
        button::Status::Hovered => mistura(c.perigo, Color::BLACK, 0.14),
        button::Status::Pressed => mistura(c.perigo, Color::BLACK, 0.26),
        button::Status::Disabled => mistura(c.elevado, c.perigo, 0.25),
        button::Status::Active => c.perigo,
    };
    button::Style {
        background: Some(Background::Color(fundo)),
        text_color: if status == button::Status::Disabled {
            c.texto_fraco
        } else {
            Color::WHITE
        },
        border: sem_borda(RAIO),
        shadow: Shadow::default(),
        snap: true,
    }
}

/// Botão flutuante ou barra de aviso de mensagens não lidas.
pub fn botao_nao_lidas(_: &Theme, status: button::Status) -> button::Style {
    let c = cores();
    let fundo = match status {
        button::Status::Hovered => mistura(c.perigo, Color::WHITE, 0.10),
        button::Status::Pressed => mistura(c.perigo, Color::BLACK, 0.10),
        button::Status::Disabled => mistura(c.fundo, c.perigo, 0.3),
        button::Status::Active => c.perigo,
    };
    button::Style {
        background: Some(Background::Color(fundo)),
        text_color: Color::WHITE,
        border: borda(Color::TRANSPARENT, 12.0),
        shadow: Shadow::default(),
        snap: true,
    }
}

/// The bar that takes back to the newest message.
pub fn botao_do_presente(_: &Theme, status: button::Status) -> button::Style {
    let c = cores();
    let fundo = match status {
        button::Status::Hovered => mistura(c.forte, c.texto, 0.08),
        button::Status::Pressed => mistura(c.forte, c.lateral, 0.3),
        _ => c.forte,
    };
    button::Style {
        background: Some(Background::Color(fundo)),
        text_color: c.texto,
        border: borda(Color::TRANSPARENT, RAIO),
        shadow: Shadow::default(),
        snap: true,
    }
}

/// Border of the chosen answer of a poll: the accent, lighter.
pub fn borda_escolhida() -> Color {
    mistura(cores().destaque, Color::WHITE, 0.32)
}

/// Background of an answer of a poll.
pub fn resposta() -> Color {
    realca(cores().elevado, 0.04)
}

/// An answer of a poll that can still be chosen.
pub fn opcao_enquete(escolhida: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let base = resposta();
        let fundo = match status {
            button::Status::Hovered => realca(base, 0.05),
            button::Status::Pressed => realca(base, 0.10),
            _ => base,
        };
        let contorno = if escolhida { borda_escolhida() } else { fundo };
        button::Style {
            background: Some(Background::Color(fundo)),
            text_color: cores().texto,
            border: borda(contorno, RAIO),
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

#[cfg(test)]
mod testes_do_veu {
    use super::*;

    #[test]
    fn the_veil_ends_up_at_the_perceived_mix() {
        let (base, cor) = (rgb(0x1a1a1e), rgb(0xdbdee1));
        let v = veu_sobre(base, cor, 0.1);
        let g = |b: f32, c: f32| (b.powf(2.2) * (1.0 - v.a) + c.powf(2.2) * v.a).powf(1.0 / 2.2);
        assert!((g(base.g, cor.g) - mistura(base, cor, 0.1).g).abs() < 0.01);
        assert_eq!(veu_sobre(base, cor, 0.0).a, 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn testa_parse_hex_cores() {
        assert_eq!(parse_hex("#ffffff"), Some(rgb(0xffffff)));
        assert_eq!(parse_hex("000000"), Some(rgb(0x000000)));
        assert_eq!(parse_hex("#7f9cf5"), Some(rgb(0x7f9cf5)));
        assert_eq!(parse_hex("invalido"), None);
        assert_eq!(parse_hex("#123"), None);
    }

    #[test]
    fn testa_luminancia_e_contraste() {
        let preto = rgb(0x000000);
        let branco = rgb(0xffffff);
        let azul = rgb(0x0000ff);
        let amarelo = rgb(0xffff00);

        assert!(luminancia(preto) < 0.1);
        assert!(luminancia(branco) > 0.9);

        // Cor escura deve pedir texto claro
        assert_eq!(sobre_contraste(preto), rgb(0xf8f8f2));
        assert_eq!(sobre_contraste(azul), rgb(0xf8f8f2));

        // Cor clara deve pedir texto escuro
        assert_eq!(sobre_contraste(branco), rgb(0x0f1115));
        assert_eq!(sobre_contraste(amarelo), rgb(0x0f1115));
    }

    #[test]
    fn testa_selecao_e_troca_de_temas() {
        assert!(define_tema("nord"));
        assert_eq!(tema_atual_id(), "nord");
        assert_eq!(cores().fundo, NORD.fundo);

        assert!(define_tema("dracula"));
        assert_eq!(tema_atual_id(), "dracula");
        assert_eq!(cores().fundo, DRACULA.fundo);

        assert!(define_tema("padrao"));
        assert_eq!(tema_atual_id(), "padrao");
        assert_eq!(cores().fundo, PADRAO.fundo);

        assert!(define_tema("grafite"));
        assert_eq!(cores().fundo, GRAFITE.fundo);

        // Tema inexistente deve falhar
        assert!(!define_tema("tema_inexistente_xyz"));
    }

    #[test]
    fn testa_lista_temas_contem_paletas_principais() {
        let lista = lista_temas();
        assert!(!lista.is_empty());
        let ids: Vec<&str> = lista.iter().map(|t| t.id.as_str()).collect();
        assert!(ids.contains(&"padrao"));
        assert!(ids.contains(&"nord"));
        assert!(ids.contains(&"dracula"));
        assert!(ids.contains(&"catppuccin"));
        assert!(ids.contains(&"tokyo-night"));
    }

    #[test]
    fn grafite_antigo_vira_o_padrao_so_uma_vez() {
        let le = |j: &str| migra(serde_json::from_str(j).unwrap()).tema;
        assert_eq!(le(r#"{"tema":"grafite"}"#), "padrao");
        assert_eq!(le(r#"{"tema":"grafite","versao":1}"#), "grafite");
        assert_eq!(le(r#"{"tema":"nord"}"#), "nord");
    }

    #[test]
    fn testa_constroi_paleta_base() {
        let bg = rgb(0x101010);
        let fg = rgb(0xeeeeee);
        let destaque = rgb(0x4a6cf7);
        let paleta = constroi_paleta_base(bg, fg, destaque, None, None);

        assert_eq!(paleta.fundo, bg);
        assert_eq!(paleta.texto, fg);
        assert_eq!(paleta.destaque, destaque);
        assert_eq!(paleta.sobre_destaque, rgb(0xf8f8f2));
    }
}
