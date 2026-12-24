//! Pictures waiting to be sent with the message, and what arrives by paste or
//! by dropping files on the window.

use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use base64::Engine as _;
use iced::widget::{Row, column, container, image, stack, svg, text};
use iced::{Alignment, Element, Length};

use super::{efeitos, fluido, uma_linha::uma_linha};
use crate::ui::fluido::button;
use crate::{Msg, anim, fraco, icones, tema};

/// The server refuses more than this in one picture.
pub const MAX_BYTES: usize = 5 * 1024 * 1024;
/// How many go in one message: the server takes 8 pictures a minute.
pub const MAX_IMAGENS: usize = 8;

/// Card and picture sides, as wide as the ones Discord shows over the field.
const CARTAO: f32 = 200.0;
const FOTO: f32 = CARTAO - 16.0;
const ENTRADA: Duration = Duration::from_millis(160);

#[derive(Debug, Clone)]
pub struct ImagemPendente {
    /// Only for the entrance animation.
    chave: String,
    pub nome: String,
    pub mime: String,
    pub base64: String,
    tamanho: usize,
    miniatura: image::Handle,
}

/// Detecta o tipo MIME da imagem por magic bytes ou extensão de arquivo.
pub fn detecta_mime(bytes: &[u8], nome: &str) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some("image/png");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    if bytes.starts_with(b"RIFF") && bytes.len() >= 12 && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }

    let ext = Path::new(nome)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());

    match ext.as_deref() {
        Some("png") => Some("image/png"),
        Some("jpg") | Some("jpeg") => Some("image/jpeg"),
        Some("gif") => Some("image/gif"),
        Some("webp") => Some("image/webp"),
        _ => None,
    }
}

/// Checks size and format and leaves everything ready to send. Decodes the
/// picture: call it away from the interface.
pub fn prepara(nome: String, bytes: Vec<u8>) -> Result<ImagemPendente, String> {
    if bytes.len() > MAX_BYTES {
        return Err("A imagem passa de 5 MB.".to_string());
    }
    let Some(mime) = detecta_mime(&bytes, &nome) else {
        return Err("Dá pra mandar PNG, JPEG, GIF ou WEBP.".to_string());
    };
    let base64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    let tamanho = bytes.len();
    let miniatura = match ::image::load_from_memory(&bytes) {
        Ok(i) => {
            let lado = FOTO as u32 * 2;
            let m = i.thumbnail(lado, lado).to_rgba8();
            image::Handle::from_rgba(m.width(), m.height(), m.into_raw())
        }
        Err(_) => image::Handle::from_bytes(bytes),
    };
    Ok(ImagemPendente {
        chave: format!("anexo-{}", fastrand::u64(..)),
        nome,
        mime: mime.to_string(),
        base64,
        tamanho,
        miniatura,
    })
}

/// A pasted screenshot has no file to send instead, so one that is too big
/// goes as JPEG.
fn prepara_print(img: ::image::DynamicImage) -> Result<ImagemPendente, String> {
    let falhou = |e| format!("Não consegui ler a imagem copiada: {e}");
    let mut bytes = Vec::new();
    img.write_to(
        &mut std::io::Cursor::new(&mut bytes),
        ::image::ImageFormat::Png,
    )
    .map_err(falhou)?;
    if bytes.len() <= MAX_BYTES {
        return prepara("imagem.png".into(), bytes);
    }
    let rgb = img.to_rgb8();
    for qualidade in [92, 80, 60] {
        bytes.clear();
        ::image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, qualidade)
            .encode_image(&rgb)
            .map_err(falhou)?;
        if bytes.len() <= MAX_BYTES {
            break;
        }
    }
    prepara("imagem.jpg".into(), bytes)
}

/// Reads the files chosen or dropped that go as pictures.
pub fn le_imagens(caminhos: Vec<PathBuf>) -> Vec<Result<ImagemPendente, String>> {
    caminhos
        .into_iter()
        .map(|c| {
            let nome = nome_de(&c);
            let bytes = std::fs::read(&c).map_err(|e| format!("Não consegui ler {nome}: {e}"))?;
            prepara(nome, bytes)
        })
        .collect()
}

pub fn nome_de(caminho: &Path) -> String {
    caminho
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Whether the file shows as a picture in the chat (the others go as files).
pub fn vai_como_imagem(caminho: &Path, tamanho: u64) -> bool {
    let ext = caminho
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp") && tamanho <= MAX_BYTES as u64
}

/// The local files of a `text/uri-list`.
pub fn arquivos_da_lista(lista: &str) -> Vec<PathBuf> {
    lista
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.strip_prefix("file://"))
        // file://host/path: the host is empty or this machine.
        .filter_map(|l| l.find('/').map(|i| &l[i..]))
        .map(|l| {
            use std::os::unix::ffi::OsStringExt;
            let mut bytes = Vec::with_capacity(l.len());
            let mut resto = l.as_bytes();
            while let [b, fim @ ..] = resto {
                let hex = fim
                    .get(..2)
                    .filter(|_| *b == b'%')
                    .and_then(|h| std::str::from_utf8(h).ok())
                    .and_then(|h| u8::from_str_radix(h, 16).ok());
                bytes.push(hex.unwrap_or(*b));
                resto = if hex.is_some() { &fim[2..] } else { fim };
            }
            PathBuf::from(std::ffi::OsString::from_vec(bytes))
        })
        .collect()
}

fn le_area(mime: &str) -> Option<Vec<u8>> {
    let s = Command::new("wl-paste")
        .args(["-n", "-t", mime])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    (s.status.success() && !s.stdout.is_empty()).then_some(s.stdout)
}

/// Text that is really a path: a file manager puts the copied files there.
pub fn parece_arquivo(texto: &str) -> bool {
    texto.starts_with('/') || texto.starts_with("file://")
}

/// What Ctrl+V brings when it is not plain text: files or a picture. Slow (it
/// talks to other programs): call it away from the interface.
pub fn cola(texto: Option<String>) -> Msg {
    let texto = texto.filter(|t| !t.is_empty());
    if texto.as_deref().is_none_or(parece_arquivo) {
        let lista = le_area("text/uri-list").unwrap_or_default();
        let arquivos = arquivos_da_lista(&String::from_utf8_lossy(&lista));
        if !arquivos.is_empty() && arquivos.iter().all(|a| a.exists()) {
            return Msg::ArquivosEscolhidos(arquivos);
        }
    }
    if let Some(t) = texto {
        return Msg::TextoColado(t.replace("\r\n", "\n"));
    }
    let imagem = arboard::Clipboard::new()
        .and_then(|mut c| c.get_image())
        .ok()
        .and_then(|i| {
            ::image::RgbaImage::from_raw(i.width as u32, i.height as u32, i.bytes.into_owned())
        })
        .map(::image::DynamicImage::from)
        .or_else(|| {
            ["image/png", "image/jpeg", "image/webp"]
                .into_iter()
                .find_map(le_area)
                .and_then(|b| ::image::load_from_memory(&b).ok())
        });
    Msg::ImagensProntas(imagem.map(prepara_print).into_iter().collect())
}

/// Starts the entrance animation of the pictures that just came in.
pub fn anuncia(imagens: &[ImagemPendente]) {
    for i in imagens {
        anim::dispara(&i.chave, ENTRADA);
    }
}

/// The pictures over the text field, side by side.
pub fn cartoes<'a>(imagens: &'a [ImagemPendente]) -> Element<'a, Msg> {
    let fila = imagens.iter().enumerate().map(|(i, img)| cartao(i, img));
    container(
        iced::widget::scrollable(Row::with_children(fila).spacing(12))
            .direction(iced::widget::scrollable::Direction::Horizontal(
                iced::widget::scrollable::Scrollbar::new()
                    .width(4)
                    .scroller_width(4)
                    .spacing(6),
            ))
            .width(Length::Fill),
    )
    .padding(iced::Padding::from([12, 14]).bottom(4))
    .into()
}

fn cartao<'a>(indice: usize, img: &'a ImagemPendente) -> Element<'a, Msg> {
    let foto = container(
        image(img.miniatura.clone())
            .content_fit(iced::ContentFit::Contain)
            .border_radius(4),
    )
    .center(FOTO)
    .height(FOTO * 0.75);
    let corpo = container(
        column![
            foto,
            column![
                uma_linha(&img.nome).size(14),
                text(super::chat::tamanho_legivel(img.tamanho as u64))
                    .size(12)
                    .style(fraco),
            ]
            .spacing(2),
        ]
        .spacing(8),
    )
    .padding(8)
    .width(CARTAO)
    .style(|_| container::Style {
        background: Some(tema::veu(tema::cores().texto, 0.06).into()),
        border: iced::border::rounded(8),
        ..Default::default()
    });
    let tira = efeitos::com_dica(
        button(
            svg(icones::lixeira())
                .width(18)
                .height(18)
                .style(tema::icone_cor(tema::cores().perigo)),
        )
        .padding(6)
        .style(tema::botao_icone(false, false))
        .on_press(Msg::CancelaImagemPendente(indice)),
        "Remover",
        iced::widget::tooltip::Position::Top,
    );
    let camadas = stack![
        corpo,
        container(container(tira).style(tema::flutuante))
            .padding(6)
            .width(CARTAO)
            .align_x(Alignment::End)
    ];
    let escala =
        anim::progresso(&img.chave).map_or(1.0, |p| 0.85 + 0.15 * (1.0 - (1.0 - p).powi(3)));
    fluido::cresce(camadas, escala, (0.5, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validacao_de_mimes_e_tamanho() {
        // PNG válido por magic bytes
        let png_bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00];
        let res = prepara("foto.png".into(), png_bytes);
        assert!(res.is_ok());
        let anexo = res.unwrap();
        assert_eq!(anexo.mime, "image/png");

        // JPEG válido por magic bytes
        let jpeg_bytes = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00];
        let res = prepara("foto.jpg".into(), jpeg_bytes);
        assert!(res.is_ok());
        assert_eq!(res.unwrap().mime, "image/jpeg");

        // Arquivo maior que 5MB deve ser recusado
        let mut grande = vec![0u8; MAX_BYTES + 10];
        grande[0..8].copy_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        let res = prepara("grande.png".into(), grande);
        assert!(res.is_err());
        assert_eq!(res.unwrap_err(), "A imagem passa de 5 MB.");

        // Formato não permitido (ex: arquivo de texto)
        let txt_bytes = b"Hello world".to_vec();
        let res = prepara("texto.txt".into(), txt_bytes);
        assert!(res.is_err());
        assert_eq!(res.unwrap_err(), "Dá pra mandar PNG, JPEG, GIF ou WEBP.");
    }

    #[test]
    fn a_huge_screenshot_still_fits() {
        // Noise: a PNG of it is as big as the pixels.
        let ruido: Vec<u8> = (0..1600 * 1400 * 4).map(|_| fastrand::u8(..)).collect();
        let img = ::image::RgbaImage::from_raw(1600, 1400, ruido).unwrap();
        let p = prepara_print(img.into()).unwrap();
        assert_eq!(p.mime, "image/jpeg");
        assert!(p.tamanho <= MAX_BYTES);
    }

    #[test]
    fn reads_the_paths_a_file_manager_copies() {
        let lista = "# x\r\nfile:///tmp/a%20b/fot%C3%A3o.png\r\nfile://pc/tmp/100%.txt\r\nhttps://x.com/a\r\n";
        assert_eq!(
            arquivos_da_lista(lista),
            [PathBuf::from("/tmp/a b/fotão.png"), "/tmp/100%.txt".into()]
        );
    }
}
