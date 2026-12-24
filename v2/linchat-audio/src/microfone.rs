//! The microphone as it comes, straight from PipeWire: PCM 16 bits, 48 kHz,
//! mono, little-endian, on stdout. For the level meter and the microphone test;
//! the call's microphone is WebRTC's own.

use std::cell::RefCell;
use std::io::Write;
use std::rc::Rc;
use std::sync::mpsc;

use anyhow::Result;
use pipewire as pw;
use pw::properties::properties;
use pw::spa;
use pw::stream::StreamRc;

/// Samples in 10 ms at 48 kHz.
const QUADRO: usize = 480;

/// Roda até o stdout fechar. `alvo`: descrição (a que o app mostra) ou
/// `node.name` do microfone (vazio = o padrão do sistema).
pub fn roda(alvo: Option<String>) -> Result<()> {
    let (tx, rx) = mpsc::channel::<Vec<f32>>();
    std::thread::Builder::new()
        .name("pw-microfone".into())
        .spawn(move || {
            if let Err(e) = captura(alvo, tx) {
                log::error!("[mic] PipeWire: {e}");
            }
        })?;

    let mut entrada: Vec<f32> = Vec::with_capacity(QUADRO * 4);
    let mut bytes = [0u8; QUADRO * 2];
    let mut saida = std::io::stdout().lock();
    while let Ok(bloco) = rx.recv() {
        entrada.extend(bloco);
        while entrada.len() >= QUADRO {
            for (b, s) in bytes
                .as_chunks_mut::<2>()
                .0
                .iter_mut()
                .zip(entrada.drain(..QUADRO))
            {
                *b = ((s * 32767.0) as i16).to_le_bytes();
            }
            if saida.write_all(&bytes).and_then(|_| saida.flush()).is_err() {
                return Ok(()); // O app principal fechou.
            }
        }
    }
    Ok(())
}

/// `node.name` of the source the app calls `alvo`. The app only knows the
/// description (that is what libwebrtc lists), and `target.object` does not
/// match descriptions: the default microphone was silently used instead.
fn no_do_microfone(
    mainloop: &pw::main_loop::MainLoopRc,
    core: &pw::core::CoreRc,
    alvo: &str,
) -> Result<Option<String>, pw::Error> {
    let achado: Rc<RefCell<Option<String>>> = Rc::default();
    let registry = core.get_registry_rc()?;
    let _nos = registry
        .add_listener_local()
        .global({
            let achado = achado.clone();
            let alvo = alvo.to_string();
            move |obj| {
                let Some(p) = obj.props else { return };
                let fonte = p
                    .get(*pw::keys::MEDIA_CLASS)
                    .is_some_and(|c| c.starts_with("Audio/Source"));
                let nome = p.get(*pw::keys::NODE_NAME);
                if fonte
                    && (nome == Some(&alvo) || p.get(*pw::keys::NODE_DESCRIPTION) == Some(&alvo))
                {
                    *achado.borrow_mut() = nome.map(String::from);
                }
            }
        })
        .register();
    // The registry answers before this sync does.
    let pedido = core.sync(0)?;
    let ml = mainloop.clone();
    let _fim = core
        .add_listener_local()
        .done(move |id, seq| {
            if id == pw::core::PW_ID_CORE && seq == pedido {
                ml.quit();
            }
        })
        .register();
    mainloop.run();
    Ok(achado.take())
}

fn captura(alvo: Option<String>, tx: mpsc::Sender<Vec<f32>>) -> Result<(), pw::Error> {
    pw::init();
    let mainloop = pw::main_loop::MainLoopRc::new(None)?;
    let context = pw::context::ContextRc::new(&mainloop, None)?;
    let core = context.connect_rc(None)?;
    let _queda = crate::audio_apps::sai_se_cair(&core, &mainloop);
    let mut props = properties! {
        *pw::keys::MEDIA_TYPE => "Audio",
        *pw::keys::MEDIA_CATEGORY => "Capture",
        *pw::keys::MEDIA_ROLE => "Communication",
        *pw::keys::NODE_NAME => "linchat-microfone",
        *pw::keys::APP_NAME => "Linchat",
    };
    if let Some(a) = alvo.filter(|a| !a.is_empty()) {
        match no_do_microfone(&mainloop, &core, &a)? {
            Some(no) => props.insert(*pw::keys::TARGET_OBJECT, no),
            None => log::warn!("[mic] microfone \"{a}\" não encontrado; usando o padrão"),
        }
    }
    let stream = StreamRc::new(core.clone(), "linchat-microfone", props)?;
    let _ouvinte = stream
        .add_local_listener_with_user_data(())
        .process(move |stream, _| {
            let Some(mut buffer) = stream.dequeue_buffer() else {
                return;
            };
            let Some(data) = buffer.datas_mut().first_mut() else {
                return;
            };
            let offset = data.chunk().offset() as usize;
            let size = data.chunk().size() as usize;
            let Some(bytes) = data.data().and_then(|b| b.get(offset..offset + size)) else {
                return;
            };
            let amostras = bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes(*b))
                .collect();
            let _ = tx.send(amostras);
        })
        .register()?;

    let mut info = spa::param::audio::AudioInfoRaw::new();
    info.set_format(spa::param::audio::AudioFormat::F32LE);
    info.set_rate(48_000);
    info.set_channels(1);
    let mut posicao = [0u32; spa::sys::SPA_AUDIO_MAX_CHANNELS as usize];
    posicao[0] = spa::sys::SPA_AUDIO_CHANNEL_MONO;
    info.set_position(posicao);
    let objeto = spa::pod::Object {
        type_: spa::utils::SpaTypes::ObjectParamFormat.as_raw(),
        id: spa::param::ParamType::EnumFormat.as_raw(),
        properties: info.into(),
    };
    let bytes: Vec<u8> = spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &spa::pod::Value::Object(objeto),
    )
    .expect("formato de áudio inválido")
    .0
    .into_inner();
    let mut params = [spa::pod::Pod::from_bytes(&bytes).unwrap()];
    stream.connect(
        spa::utils::Direction::Input,
        None,
        pw::stream::StreamFlags::AUTOCONNECT
            | pw::stream::StreamFlags::MAP_BUFFERS
            | pw::stream::StreamFlags::RT_PROCESS,
        &mut params,
    )?;
    mainloop.run();
    Ok(())
}
