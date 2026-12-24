#!/usr/bin/env node
// Link previews: runs the block of server.js that opens pages, on its own,
// against pages served here. No server needed: node scripts/previa-smoke-test.js
const fs = require('fs');
const path = require('path');
const http = require('http');
const https = require('https');
const net = require('net');
const crypto = require('crypto');
const dns = require('dns').promises;

const fonte = fs.readFileSync(path.join(__dirname, '..', 'server.js'), 'utf8');
const bloco = fonte.slice(fonte.indexOf('// --- Link previews'), fonte.indexOf('const buscasDeJogo'));
const mime = fonte.slice(fonte.indexOf('function sniffImageMime'), fonte.indexOf('// --- Arquivos anexados'));
function carrega(local) {
  return new Function('net', 'dns', 'http', 'https', 'crypto', 'process', mime + bloco +
    'return { ipPublico, buscaIpPublico, urlDePrevia, abrePagina, leMetas, textoDeHtml, montaPrevia, previaDeLink, imagensDePrevia, podePedirPrevia };')(
    net, dns, http, https, crypto, { env: { PREVIA_LOCAL: local ? '1' : '' } });
}

let total = 0, falhas = 0;
function confere(cond, nome) { total++; if (!cond) falhas++; console.log((cond ? '  OK  ' : '  FALHOU  ') + nome); }

const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64');
let voltas = 0;
const paginas = {
  '/artigo': ['text/html; charset=utf-8', `<html><head><title>Errado</title>
    <meta property="og:title" content="Título &amp;amp; &quot;aspas&quot; > sinal"><meta content='Um  resumo&#33;' property='og:description'>
    <meta name=theme-color content=#12AB34><meta property="og:image" content="/foto.png"><meta property="og:image:width" content="1200">
    <meta property="og:image:height" content="630"><meta name="twitter:card" content="summary_large_image"></head>`],
  '/simples': ['text/html', '<title>Só o título</title>'],
  '/latin': ['text/html; charset=iso-8859-1', Buffer.from('<title>Ação</title>', 'latin1')],
  '/vazia': ['text/html', '<p>nada</p>'],
  '/foto.png': ['image/png', PNG],
  '/falsa.png': ['image/png', '<script>'],
  '/dados': ['application/json', '{}'],
  '/enorme': ['text/html', '<title>Grande</title>' + 'x'.repeat(3e6)],
  '/meta-privada': ['text/html', '<title>x</title><meta property="og:image" content="http://169.254.169.254/latest">'],
  '/hostil': ['text/html', '<meta "'.repeat(70000)]
};
const servidor = http.createServer((req, res) => {
  if (req.url === '/redireciona') { res.writeHead(302, { Location: '/simples' }); res.end(); return; }
  if (req.url === '/laco') { voltas++; res.writeHead(302, { Location: '/laco' }); res.end(); return; }
  if (req.url === '/lenta') { res.writeHead(200, { 'Content-Type': 'text/html' }); res.write('<title>'); return; }
  const p = paginas[req.url];
  if (!p) { res.writeHead(404); res.end(); return; }
  res.writeHead(200, { 'Content-Type': p[0] }); res.end(p[1]);
});

async function main() {
  await new Promise(r => servidor.listen(0, '127.0.0.1', r));
  const base = `http://127.0.0.1:${servidor.address().port}`;
  const L = carrega(true), P = carrega(false);
  const previa = (c) => L.montaPrevia(new URL(base + c));

  let p = await previa('/artigo');
  confere(p.titulo === 'Título & "aspas" > sinal' && p.descricao === 'Um resumo!', 'título e descrição com entidades');
  confere(p.cor === '#12ab34' && p.grande && p.largura === 1200 && p.altura === 630, 'cor, tamanho e formato da imagem');
  confere(L.imagensDePrevia.get(p.imagem.split('/').pop()).href === base + '/foto.png', 'imagem relativa vira endereço completo');
  confere((await previa('/simples')).titulo === 'Só o título', 'página só com <title>');
  confere((await previa('/latin')).titulo === 'Ação', 'página em latin1');
  confere((await previa('/redireciona')).titulo === 'Só o título', 'segue redirecionamento');
  confere(await previa('/laco') === null && voltas === 5, 'desiste de redirecionamento sem fim');
  confere(await previa('/vazia') === null && await previa('/dados') === null && await previa('/nada') === null, 'sem o que mostrar: nada');
  p = await previa('/foto.png');
  confere(p.imagem && p.titulo === '', 'link direto de imagem');
  confere(await previa('/falsa.png') === null, 'imagem que não é imagem é recusada');
  confere((await previa('/enorme')).titulo === 'Grande', 'página enorme: lê só o começo');
  confere(await L.abrePagina(new URL(base + '/enorme'), 1000) === null, 'imagem acima do limite é recusada');
  let t = Date.now();
  await previa('/hostil');
  confere(Date.now() - t < 500, 'página hostil não prende o servidor');
  t = Date.now();
  confere(await previa('/lenta') === null && Date.now() - t < 7000, 'página que não termina tem prazo');

  for (const ip of ['127.0.0.1', '10.0.0.5', '172.20.1.1', '192.168.0.1', '169.254.169.254', '100.64.0.1', '0.0.0.0', '::1', '::ffff:127.0.0.1',
    'fe80::1', 'fd00::1', '64:ff9b::7f00:1', '2002:7f00:1::', '::']) confere(!P.ipPublico(ip), `endereço interno recusado: ${ip}`);
  confere(P.ipPublico('1.1.1.1') && P.ipPublico('2606:4700:4700::1111'), 'endereço público aceito');
  for (const u of ['http://127.0.0.1/', 'http://2130706433/', 'http://0x7f.1/', 'http://[::1]/', 'http://[::ffff:7f00:1]/', 'ftp://exemplo.com/', 'file:///etc/passwd',
    'http://exemplo.com:8090/', 'http://a:b@exemplo.com/', 'nada']) confere(P.urlDePrevia(u) === null, `link recusado: ${u}`);
  confere(P.urlDePrevia('https://exemplo.com:443/a').href === 'https://exemplo.com/a', 'link comum aceito');
  const erro = await new Promise(r => P.buscaIpPublico('localhost', {}, r));
  confere(erro instanceof Error, 'nome que aponta para dentro é recusado');
  confere(P.urlDePrevia('/x', new URL('http://10.0.0.1/')) === null, 'redirecionamento para dentro é recusado');

  const a = L.previaDeLink(new URL(base + '/artigo')), b = L.previaDeLink(new URL(base + '/artigo'));
  confere(a === b, 'pedidos iguais abrem a página uma vez só');
  await a;
  let ok = 0; for (let i = 0; i < 200; i++) if (L.podePedirPrevia('u1')) ok++;
  confere(ok === 120 && L.podePedirPrevia('u2'), 'limite por pessoa');

  console.log(`\n${total - falhas}/${total} checagens OK`);
  process.exit(falhas ? 1 : 0);
}
main().catch(e => { console.error(e); process.exit(1); });
