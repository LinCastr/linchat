#!/usr/bin/env bash
# dist/appimage/build-appimage.sh — Constrói a estrutura do AppDir e gera o AppImage
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/../.." && pwd)"
APPDIR="${ROOT_DIR}/build/AppDir"
OUTPUT_DIR="${ROOT_DIR}/dist/output"

echo "==> Compilando binários de release..."
cargo build --release --locked --manifest-path "${ROOT_DIR}/v2/Cargo.toml"

echo "==> Preparando estrutura do AppDir em ${APPDIR}..."
rm -rf "${APPDIR}"
mkdir -p "${APPDIR}/usr/bin" \
         "${APPDIR}/usr/share/applications" \
         "${APPDIR}/usr/share/icons/hicolor/256x256/apps" \
         "${OUTPUT_DIR}"

# Instala binários e metadados na hierarquia
install -m 755 "${ROOT_DIR}/v2/target/release/linchat" "${APPDIR}/usr/bin/linchat"
install -m 755 "${ROOT_DIR}/v2/target/release/linchat-audio" "${APPDIR}/usr/bin/linchat-audio"
install -m 644 "${ROOT_DIR}/linchat.desktop" "${APPDIR}/usr/share/applications/linchat.desktop"
install -m 644 "${ROOT_DIR}/v2/cliente/assets/icone-256.png" "${APPDIR}/usr/share/icons/hicolor/256x256/apps/linchat.png"

# Arquivos raiz obrigatórios pelo padrão AppImage
install -m 755 "${SCRIPT_DIR}/AppRun" "${APPDIR}/AppRun"
cp "${ROOT_DIR}/linchat.desktop" "${APPDIR}/linchat.desktop"
cp "${ROOT_DIR}/v2/cliente/assets/icone-256.png" "${APPDIR}/linchat.png"

echo "✓ AppDir preparado com sucesso."

# Se o appimagetool estiver instalado, gera o executável AppImage
if command -v appimagetool >/dev/null 2>&1; then
    echo "==> Gerando Linchat-x86_64.AppImage com appimagetool..."
    ARCH=x86_64 appimagetool "${APPDIR}" "${OUTPUT_DIR}/Linchat-x86_64.AppImage"
    echo "✓ AppImage gerado em: ${OUTPUT_DIR}/Linchat-x86_64.AppImage"
else
    echo "ℹ Nota: 'appimagetool' não encontrado no PATH."
    echo "  O diretório ${APPDIR} está pronto para ser empacotado."
fi
