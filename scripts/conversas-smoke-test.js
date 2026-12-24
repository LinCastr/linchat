#!/usr/bin/env node
// Teste de fumaça das conversas (v3), ponta a ponta contra um servidor de
// verdade: conversa direta, grupos, canal de avisos, chamada e toque, mensagens
// de sistema, salas por nome desligadas e convite por link.
//
// Uso:
//   WORDLE_PALAVRA=crane TOQUE_MS=1500 AVISOS_GRACA_MS=300 PORT=8099 node server.js &
//   node scripts/conversas-smoke-test.js http://localhost:8099
//
// O servidor TEM que subir com `WORDLE_PALAVRA=crane` (palavra fixa do dia) e `TOQUE_MS` pequeno (o toque de produção dura
// 30s) e, de preferência, `AVISOS_GRACA_MS`. Essas duas variáveis só existem
// pra teste.
//
// A suíte cria contas, amizades, grupos e histórico. Rode contra um servidor
// DESCARTÁVEL (cópia do server.js numa pasta temporária — o `chatdata/` mora
// ao lado do arquivo). Por isso ela se recusa a falar com host que não seja
// local, a menos que se passe `--permite-remoto`.
//
// Precisa do módulo `ws` (o mesmo do servidor).

const args = process.argv.slice(2);
const permiteRemoto = args.includes('--permite-remoto');
const base = (args.find(a => !a.startsWith('--')) || 'http://localhost:8099').replace(/\/$/, '')
  .replace(/^ws/, 'http');
const wsUrl = base.replace(/^http/, 'ws');
const host = new URL(base).hostname;
if (!permiteRemoto && !['localhost', '127.0.0.1', '[::1]'].includes(host)) {
  console.error(`Recusado: ${host} não é local. Esta suíte cria contas e grupos.`);
  process.exit(2);
}

const WebSocket = require('ws');

let falhas = 0;
let total = 0;
function confere(cond, nome, detalhe) {
  total++;
  if (cond) console.log('  OK  ' + nome);
  else { falhas++; console.log('  FALHOU  ' + nome + (detalhe ? '  -> ' + detalhe : '')); }
}
const secao = t => console.log('\n' + t);
const espera = ms => new Promise(r => setTimeout(r, ms));

async function http(metodo, caminho, corpo, cookie) {
  const r = await fetch(base + caminho, {
    method: metodo,
    headers: { 'Content-Type': 'application/json', ...(cookie ? { Cookie: cookie } : {}) },
    body: corpo ? JSON.stringify(corpo) : undefined
  });
  const texto = await r.text();
  let json = null; try { json = JSON.parse(texto); } catch { /* não é JSON */ }
  return { s: r.status, j: json, h: r.headers };
}

const sufixo = Math.random().toString(36).slice(2, 7);
async function criaConta(prefixo) {
  const usuario = `${prefixo}${sufixo}`;
  const r = await http('POST', '/api/conta/criar', { usuario, senha: 'senha-de-teste-123', nome: prefixo });
  if (r.s !== 200) throw new Error(`não consegui criar ${usuario}: ${r.s} ${JSON.stringify(r.j)}`);
  const ck = (r.h.get('set-cookie') || '').split(';')[0];
  const perfil = await http('GET', '/api/perfil/' + usuario, null, ck);
  return { usuario, ck, uid: perfil.j.uid, nome: prefixo };
}

function abreWs(cookie) {
  return new Promise((resolve, reject) => {
    const w = new WebSocket(wsUrl, { headers: cookie ? { Cookie: cookie } : {} });
    w.msgs = [];
    w.fechou = null;
    w.on('message', d => { try { w.msgs.push(JSON.parse(d)); } catch { /* ignora */ } });
    w.on('close', c => { w.fechou = c; });
    w.on('open', () => resolve(w));
    w.on('error', reject);
  });
}
const envia = (w, o) => w.send(JSON.stringify(o));
const todos = (w, tipo, f) => w.msgs.filter(m => m.type === tipo && (!f || f(m)));
const primeiro = (w, tipo, f) => todos(w, tipo, f)[0];

// 1x1 PNG mínimo (assinatura + bytes): basta para o `sniffImageMime`.
const PNG = Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), Buffer.alloc(40, 1)]);

async function main() {
  const A = await criaConta('ana'), B = await criaConta('bob'), C = await criaConta('cai'), D = await criaConta('duda');
  const contas = [A, B, C, D];
  for (const o of [B, C]) {
    await http('POST', '/api/amigos/pedir', { usuario: o.usuario }, A.ck);
    await http('POST', '/api/amigos/responder', { uid: A.uid, aceita: true }, o.ck);
  }
  // C e D são amigos também: serve para "membro adiciona amigo dele".
  await http('POST', '/api/amigos/pedir', { usuario: D.usuario }, C.ck);
  await http('POST', '/api/amigos/responder', { uid: C.uid, aceita: true }, D.ck);

  // --- relay credentials (server started with TURN_SECRET=teste) ----------
  secao('ICE  relay only for who is logged in');
  const relay = async (headers) => {
    const { iceServers } = await (await fetch(base + '/api/ice-config', { headers })).json();
    return { stun: iceServers.length > 0, cred: iceServers.find(s => s.credential) };
  };
  let ice = await relay({ 'X-Forwarded-For': '203.0.113.9' });
  confere(ice.stun && !ice.cred, 'no session: STUN only');
  ice = await relay({ 'X-Forwarded-For': '203.0.113.9', cookie: A.ck });
  const signed = ice.cred && require('crypto').createHmac('sha1', 'teste').update(ice.cred.username).digest('base64');
  confere(ice.cred?.credential === signed && Number(ice.cred.username) > Date.now() / 1000 + 86400, 'logged in: signed credential that expires');
  const old = new WebSocket(base.replace('http', 'ws'), { headers: { cookie: A.ck, 'X-Forwarded-For': '203.0.113.9' } });
  await new Promise(ok => old.on('open', ok));
  ice = await relay({ 'X-Forwarded-For': '203.0.113.9' });
  confere(!!ice.cred, 'older app, socket open from the same address: relay');
  old.close();

  // --- A1/A2: conversa direta e grupos ----------------------------------
  secao('A1/A2  conversas e grupos (HTTP)');
  let r = await http('GET', '/api/conversas');
  confere(r.s === 401, 'sem sessão: 401');
  r = await http('POST', '/api/conversas/dm', { uid: D.uid }, A.ck);
  confere(r.s === 403, 'não-amigo não abre conversa direta (403)');
  r = await http('POST', '/api/conversas/dm', { uid: B.uid }, A.ck);
  confere(r.s === 200 && r.j.conversa.tipo === 'dm', 'amigo abre conversa direta');
  const dm = r.j.conversa;
  r = await http('POST', '/api/conversas/dm', { uid: A.uid }, B.ck);
  confere(r.j && r.j.conversa.id === dm.id, 'conversa direta é única por par');
  r = await http('POST', '/api/grupos', { membros: [B.uid, D.uid] }, A.ck);
  confere(r.s === 403, 'grupo com não-amigo recusado (403)');
  r = await http('POST', '/api/grupos', { membros: [] }, A.ck);
  confere(r.s === 400, 'grupo sem ninguém recusado (400)');
  r = await http('POST', '/api/grupos', { membros: [B.uid, C.uid] }, A.ck);
  confere(r.s === 200 && r.j.conversa.membros.length === 3 && r.j.conversa.dono === A.uid, 'grupo criado com 3 membros, dono = quem criou');
  const g = r.j.conversa;
  confere(g.nome.includes('ana') && g.nome.includes('bob'), 'nome padrão lista os membros', g.nome);
  r = await http('POST', '/api/grupos/' + g.id, { nome: 'Os Cria' }, B.ck);
  confere(r.s === 200 && r.j.conversa.nome === 'Os Cria', 'qualquer membro renomeia');
  r = await http('POST', '/api/grupos/' + g.id, { nome: '' }, B.ck);
  confere(r.s === 400, 'nome vazio recusado');
  r = await http('POST', '/api/grupos/' + g.id, { nome: 'x'.repeat(61) }, B.ck);
  confere(r.s === 400, 'nome com 61 caracteres recusado');
  r = await http('POST', '/api/grupos/' + g.id, { nome: 'Invasor' }, D.ck);
  confere(r.s === 404, 'não-membro não mexe no grupo (404)');
  r = await http('POST', `/api/grupos/${g.id}/icone`, { gif: 'https://exemplo.com/x.gif' }, A.ck);
  confere(r.s === 400, 'GIF fora do provedor recusado');
  r = await http('POST', `/api/grupos/${g.id}/icone`, { gif: 'https://media.giphy.com/m/x.gif' }, A.ck);
  confere(r.s === 200 && /giphy/.test(r.j.conversa.icone), 'ícone por GIF');
  r = await http('POST', `/api/grupos/${g.id}/icone`, { data: PNG.toString('base64') }, A.ck);
  confere(r.s === 200 && /\/icone\?v=/.test(r.j.conversa.icone), 'ícone por imagem');
  const urlIcone = r.j.conversa.icone;
  let rr = await fetch(base + urlIcone, { headers: { Cookie: C.ck } });
  confere(rr.status === 200 && rr.headers.get('content-type') === 'image/png', 'ícone servido a membro');
  rr = await fetch(base + urlIcone, { headers: { Cookie: D.ck } });
  confere(rr.status === 404, 'ícone negado a não-membro');
  r = await http('POST', `/api/grupos/${g.id}/icone`, { data: Buffer.from('isto não é imagem').toString('base64') }, A.ck);
  confere(r.s === 400, 'bytes que não são imagem recusados');
  r = await http('DELETE', `/api/grupos/${g.id}/icone`, null, A.ck);
  confere(r.s === 200 && r.j.conversa.icone === null, 'ícone removido');
  r = await http('POST', `/api/grupos/${g.id}/membros`, { uids: [D.uid] }, A.ck);
  confere(r.s === 403, 'só adiciona amigo de quem adiciona (403)');
  r = await http('POST', `/api/grupos/${g.id}/membros`, { uids: [D.uid] }, C.ck);
  confere(r.s === 200 && r.j.conversa.membros.length === 4, 'membro adiciona amigo dele');
  r = await http('DELETE', `/api/grupos/${g.id}/membros/${D.uid}`, null, B.ck);
  confere(r.s === 403, 'não-dono não remove (403)');

  // --- A3: entrar pelo WebSocket -----------------------------------------
  secao('A3  entrar na conversa (WebSocket)');
  let w = await abreWs(D.ck);
  // D ainda está no grupo (foi adicionado acima): testa com um não-membro de verdade.
  const E = await criaConta('eva');
  let we = await abreWs(E.ck);
  envia(we, { type: 'join', conversa: g.id });
  await espera(200);
  confere(!!primeiro(we, 'join-denied', m => m.reason === 'nao-membro'), 'não-membro recusado (nao-membro)');
  we.close();
  const wa0 = await abreWs(A.ck);
  envia(wa0, { type: 'join', room: 'sala-antiga' });
  await espera(200);
  confere(!!primeiro(wa0, 'join-denied', m => m.reason === 'sem-conversa'), 'join por nome de sala recusado (sem-conversa)');
  wa0.close();
  const wn = await abreWs();
  envia(wn, { type: 'join', conversa: g.id });
  await espera(200);
  confere(!!primeiro(wn, 'join-denied', m => m.reason === 'nao-membro'), 'sem sessão recusado');
  wn.close(); w.close();

  // --- A4: canal de avisos ------------------------------------------------
  secao('A4  canal de avisos');
  const nv = await abreWs();
  envia(nv, { type: 'avisos' });
  await espera(150);
  confere(!!primeiro(nv, 'avisos-negado'), 'sem sessão: avisos-negado');
  nv.close();
  const av = {};
  for (const c of [A, B, C, D]) { av[c.nome] = await abreWs(c.ck); envia(av[c.nome], { type: 'avisos' }); }
  await espera(300);
  confere(!!primeiro(av.ana, 'avisos-ok'), 'avisos-ok');
  confere(!!primeiro(av.ana, 'status-amigo', m => m.uid === B.uid && m.status !== 'offline'), 'amigo online aparece');
  const g2 = (await http('POST', '/api/grupos', { membros: [B.uid] }, A.ck)).j.conversa;
  await espera(200);
  confere(!!primeiro(av.ana, 'conversa-nova', m => m.conversa.id === g2.id) && !!primeiro(av.bob, 'conversa-nova', m => m.conversa.id === g2.id), 'conversa-nova para os membros');
  confere(!primeiro(av.cai, 'conversa-nova', m => m.conversa.id === g2.id), 'quem é de fora não recebe');
  await http('POST', '/api/grupos/' + g2.id, { nome: 'Novo Nome' }, B.ck);
  await espera(200);
  const mud = todos(av.ana, 'conversa-mudou').pop();
  confere(mud && mud.conversa.nome === 'Novo Nome' && mud.conversa.membros.length === 2, 'conversa-mudou com nome e membros');
  await http('POST', '/api/grupos/' + g2.id + '/membros', { uids: [C.uid] }, A.ck);
  await espera(200);
  confere(!!primeiro(av.cai, 'conversa-mudou', m => m.conversa.id === g2.id), 'quem entrou no grupo é avisado');
  // chamada + mensagem
  const ra = await abreWs(A.ck), rb = await abreWs(B.ck);
  envia(ra, { type: 'join', conversa: g2.id });
  await espera(250);
  const ch = todos(av.bob, 'chamada', m => m.conversa === g2.id);
  confere(ch.length === 1 && ch[0].ativa && ch[0].dentro.join() === A.uid, 'chamada ativa avisada');
  envia(rb, { type: 'join', conversa: g2.id, espectador: true });
  envia(rb, { type: 'mode-state', espectador: true });
  await espera(250);
  confere(todos(av.cai, 'chamada', m => m.conversa === g2.id).length === 1, 'espectador não muda a chamada');
  envia(rb, { type: 'mode-state', espectador: false });
  await espera(250);
  confere(todos(av.cai, 'chamada', m => m.conversa === g2.id).pop().dentro.length === 2, 'sair do modo espectador entra na chamada');
  envia(ra, { type: 'chat', text: 'oi turma' });
  await espera(250);
  const aviso = primeiro(av.cai, 'mensagem', m => m.previa === 'oi turma');
  confere(aviso && aviso.conversa === g2.id && aviso.autor === 'ana', 'mensagem chega a quem está fora da sala');
  await http('POST', '/api/status', { status: 'ocupado' }, A.ck);
  await espera(200);
  confere(!!primeiro(av.bob, 'status-amigo', m => m.uid === A.uid && m.status === 'ocupado'), 'status do amigo chega');
  await http('POST', '/api/atividade', { atividade: { jogo: { nome: 'Jogo de Teste' } } }, A.ck);
  await espera(200);
  confere(!!todos(av.bob, 'atividade-amigo').pop(), 'atividade do amigo chega');
  ra.close(); rb.close();
  await espera(300);
  const fim = todos(av.cai, 'chamada', m => m.conversa === g2.id).pop();
  confere(fim && !fim.ativa && fim.dentro.length === 0, 'chamada termina quando todos saem');

  // --- A5: chamada e toque -------------------------------------------------
  secao('A5  chamada e toque');
  const g3 = (await http('POST', '/api/grupos', { membros: [B.uid, C.uid] }, A.ck)).j.conversa;
  await espera(150);
  envia(av.duda, { type: 'ligar', conversa: g3.id });
  await espera(150);
  confere(!!primeiro(av.duda, 'toque-erro', m => m.motivo === 'nao-membro'), 'não-membro não liga');
  envia(av.ana, { type: 'ligar', conversa: g3.id });
  await espera(250);
  const tb = primeiro(av.bob, 'toque', m => m.conversa === g3.id);
  const tc = primeiro(av.cai, 'toque', m => m.conversa === g3.id);
  confere(!!tb && !!tc && tb.quem.uid === A.uid, 'os de fora recebem o toque de quem ligou');
  confere(!primeiro(av.ana, 'toque', m => m.conversa === g3.id), 'quem liga não recebe toque');
  const ch0 = primeiro(av.ana, 'chamada', m => m.conversa === g3.id && Array.isArray(m.chamando) && m.chamando.length);
  confere(ch0 && ch0.chamando.includes(B.uid) && ch0.chamando.includes(C.uid), 'evento chamada lista quem está tocando (chamando)');
  const duracao = tb ? tb.duracaoMs : 30000;
  confere(duracao <= 10000, 'servidor com TOQUE_MS pequeno', `duracaoMs=${duracao}; suba o servidor com TOQUE_MS=1500`);
  const xa = await abreWs(A.ck), xb = await abreWs(B.ck);
  envia(xa, { type: 'join', conversa: g3.id });
  await espera(200);
  envia(xb, { type: 'join', conversa: g3.id });
  await espera(250);
  confere(!!primeiro(av.bob, 'toque-fim', m => m.conversa === g3.id && m.motivo === 'atendeu'), 'entrar na chamada atende o toque');
  envia(av.cai, { type: 'recusar', conversa: g3.id });
  await espera(200);
  confere(!!primeiro(av.cai, 'toque-fim', m => m.conversa === g3.id && m.motivo === 'recusou'), 'recusar encerra o próprio toque');
  confere(!primeiro(av.ana, 'toque-fim', m => m.conversa === g3.id), 'recusar não afeta quem está na chamada');
  envia(av.cai, { type: 'tocar-de-novo', conversa: g3.id, uid: B.uid });
  await espera(150);
  confere(!!primeiro(av.cai, 'toque-erro', m => m.motivo === 'nao-esta-na-chamada'), 'só quem está dentro toca de novo');
  envia(xa, { type: 'tocar-de-novo', conversa: g3.id, uid: B.uid });
  await espera(150);
  confere(!!primeiro(xa, 'toque-erro', m => m.motivo === 'alvo-na-chamada'), 'não toca para quem já está dentro');
  envia(xa, { type: 'tocar-de-novo', conversa: g3.id, uid: C.uid });
  await espera(200);
  confere(todos(av.cai, 'toque', m => m.conversa === g3.id).length === 2, 'tocar de novo chega ao alvo');
  envia(xa, { type: 'tocar-de-novo', conversa: g3.id, uid: C.uid });
  await espera(150);
  confere(!!primeiro(xa, 'toque-erro', m => m.motivo === 'limite'), 'limite de uma vez a cada 10s por alvo');
  await espera(duracao + 400);
  confere(!!primeiro(av.cai, 'toque-fim', m => m.conversa === g3.id && m.motivo === 'tempo'), 'sem resposta: toque acaba por tempo');
  xa.close(); xb.close();
  await espera(300);
  // cancelado: liga, entra, sai antes do tempo
  const dm2 = (await http('POST', '/api/conversas/dm', { uid: C.uid }, A.ck)).j.conversa;
  const ya = await abreWs(A.ck);
  envia(ya, { type: 'ligar', conversa: dm2.id });
  envia(ya, { type: 'join', conversa: dm2.id });
  await espera(200);
  ya.close();
  await espera(300);
  confere(!!primeiro(av.cai, 'toque-fim', m => m.conversa === dm2.id && m.motivo === 'cancelado'), 'chamada sem ninguém dentro cancela o toque');
  // snapshot: canal aberto no meio do toque
  const za = await abreWs(A.ck);
  envia(za, { type: 'ligar', conversa: dm2.id });
  await espera(150);
  const av2 = await abreWs(C.ck); envia(av2, { type: 'avisos' });
  await espera(250);
  confere(!!primeiro(av2, 'toque', m => m.conversa === dm2.id), 'canal novo recebe o toque em andamento');
  av2.close(); za.close();

  // --- A6: mensagens de sistema --------------------------------------------
  secao('A6  mensagens de sistema');
  const wh = await abreWs(B.ck);
  envia(wh, { type: 'join', conversa: g3.id });
  await espera(300);
  const hist = primeiro(wh, 'chat-history');
  const sist = hist ? hist.messages.filter(m => m.type === 'sistema') : [];
  confere(sist.some(m => m.sys === 'grupo' && /criou o grupo/.test(m.texto)), 'criação do grupo no histórico');
  confere(!sist.some(m => m.sys === 'perdida'), 'sem linha "não atendeu" (quem perdeu vê só "Você perdeu uma chamada")');
  confere(sist.some(m => m.sys === 'chamada' && /durou/.test(m.texto)), 'duração da chamada no histórico');
  const alvoSys = sist[0];
  if (alvoSys) {
    envia(wh, { type: 'chat-delete', id: alvoSys.id });
    envia(wh, { type: 'chat-edit', id: alvoSys.id, text: 'adulterado' });
    envia(wh, { type: 'chat-react', id: alvoSys.id, emoji: '👍' });
    envia(wh, { type: 'chat-pin', id: alvoSys.id });
    await espera(300);
    const wh2 = await abreWs(B.ck);
    envia(wh2, { type: 'join', conversa: g3.id });
    await espera(300);
    const depois = (primeiro(wh2, 'chat-history') || { messages: [] }).messages.filter(m => m.type === 'sistema');
    const igual = depois.find(m => m.id === alvoSys.id);
    confere(depois.length === sist.length && igual && igual.texto === alvoSys.texto, 'mensagem de sistema não apaga nem edita');
    confere(!todos(wh, 'chat-pin').length && !todos(wh, 'chat-react').length, 'não fixa nem reage');
    wh2.close();
  }
  wh.close();

  // --- unread messages survive closing the app ------------------------------
  secao('A6b  unread messages');
  const gu = (await http('POST', '/api/grupos', { membros: [C.uid] }, A.ck)).j.conversa;
  const naoLidas = async (quem) => (await http('GET', '/api/conversas', null, quem.ck)).j.conversas.find(c => c.id === gu.id).naoLidas;
  const wu = await abreWs(A.ck);
  envia(wu, { type: 'join', conversa: gu.id, espectador: true });
  await espera(200);
  envia(wu, { type: 'chat', text: 'before' });
  await espera(200);
  confere(await naoLidas(C) === 0, 'an app that never told what was read has nothing unread');
  av.cai.close();
  const c1 = await abreWs(C.ck), c2 = await abreWs(C.ck);
  for (const w of [c1, c2]) envia(w, { type: 'avisos', lidas: true });
  await espera(200);
  confere(await naoLidas(C) === 0, 'first time: everything so far counts as read');
  c1.close();
  for (const text of ['one', 'two']) { envia(wu, { type: 'chat', text }); await espera(150); }
  confere(await naoLidas(C) === 2, 'what arrives with the app closed is unread');
  confere(await naoLidas(A) === 0, 'not for who wrote it');
  const c3 = await abreWs(C.ck);
  envia(c3, { type: 'avisos', lidas: true });
  envia(c3, { type: 'lida', conversa: gu.id });
  await espera(200);
  confere(await naoLidas(C) === 0, 'reading it clears the count');
  confere(!!primeiro(c2, 'lida', m => m.conversa === gu.id) && !primeiro(c3, 'lida'), 'the other devices are told');
  envia(av.ana, { type: 'ligar', conversa: gu.id });
  const naChamada = await abreWs(A.ck);
  envia(naChamada, { type: 'join', conversa: gu.id });
  await espera(2000);
  naChamada.close(); wu.close();
  await espera(500);
  confere(await naoLidas(C) === 1, 'a missed call is unread');
  confere(!!primeiro(c3, 'mensagem', m => m.conversa === gu.id && m.sys === 'chamada' && m.conta === true), 'and the notice says it counts');
  c2.close(); c3.close();
  av.cai = await abreWs(C.ck); envia(av.cai, { type: 'avisos' });
  await espera(200);

  // --- remoção do grupo: kicked --------------------------------------------
  secao('A2/A3  remover e sair (efeito na conexão)');
  const kb = await abreWs(B.ck);
  envia(kb, { type: 'join', conversa: g.id });
  await espera(250);
  r = await http('DELETE', `/api/grupos/${g.id}/membros/${B.uid}`, null, A.ck);
  await espera(300);
  confere(r.s === 200, 'dono remove membro');
  confere(!!primeiro(kb, 'kicked', m => m.motivo === 'removido') && kb.fechou === 4003, 'removido recebe kicked e a conexão fecha');
  const kb2 = await abreWs(B.ck);
  envia(kb2, { type: 'join', conversa: g.id });
  await espera(200);
  confere(!!primeiro(kb2, 'join-denied', m => m.reason === 'nao-membro'), 'removido não reentra');
  kb2.close();
  r = await http('POST', `/api/grupos/${g.id}/sair`, null, A.ck);
  confere(r.s === 200, 'dono sai');
  r = await http('GET', '/api/conversas', null, C.ck);
  const gg = r.j.conversas.find(x => x.id === g.id);
  confere(gg && gg.dono === C.uid, 'posse passa ao membro mais antigo', gg ? gg.dono : 'grupo sumiu');
  r = await http('GET', '/api/conversas', null, A.ck);
  confere(!r.j.conversas.find(x => x.id === g.id), 'quem saiu não vê mais o grupo');

  // --- A7: salas por nome desligadas ----------------------------------------
  secao('A7  salas por nome desligadas');
  r = await http('GET', '/api/rooms', null, A.ck);
  confere(r.s === 410, '/api/rooms responde 410');
  const sa = await abreWs(A.ck), sb = await abreWs(C.ck);
  envia(sa, { type: 'join', conversa: g3.id });
  envia(sb, { type: 'join', conversa: g3.id });
  await espera(250);
  const idc = todos(sa, 'peer-joined').pop();
  const info = primeiro(sb, 'room-info');
  confere(info && info.locked === undefined && info.conversa === g3.id, 'room-info sem senha de sala');
  if (idc) {
    envia(sa, { type: 'room-kick', id: idc.id });
    envia(sa, { type: 'room-mute', id: idc.id, muted: true });
    envia(sa, { type: 'room-set-password', password: 'x' });
    await espera(300);
  }
  confere(sb.fechou === null && !todos(sb, 'kicked').length && !todos(sb, 'force-mute').length && !todos(sb, 'room-password').length, 'room-kick, room-mute e room-set-password ignorados');
  sa.close(); sb.close();

  // --- A8: convite por link ---------------------------------------------------
  secao('A8  convite por link');
  const g4 = (await http('POST', '/api/grupos', { membros: [B.uid] }, A.ck)).j.conversa;
  r = await http('POST', `/api/grupos/${g4.id}/convite`, null, B.ck);
  confere(r.s === 403, 'só o dono gera o convite');
  r = await http('POST', `/api/grupos/${g4.id}/convite`, null, A.ck);
  const t1 = r.j && r.j.convite;
  confere(r.s === 200 && /^[0-9a-f]{48}$/.test(t1 || ''), 'dono gera o token');
  r = await http('GET', '/api/conversas', null, B.ck);
  const gb = r.j.conversas.find(x => x.id === g4.id);
  confere(gb && gb.convite === undefined && gb.temConvite === true, 'membro não vê o token');
  r = await http('GET', '/api/convites/' + t1, null, D.ck);
  confere(r.s === 200 && r.j.membros === 2 && r.j.jaMembro === false, 'prévia do convite');
  r = await http('POST', '/api/convites/' + t1, null, D.ck);
  confere(r.s === 200 && r.j.conversa.membros.length === 3, 'abrir o link logado entra no grupo');
  r = await http('POST', '/api/convites/' + t1, null, D.ck);
  confere(r.s === 200 && r.j.conversa.membros.length === 3, 'abrir de novo não duplica');
  r = await http('POST', `/api/grupos/${g4.id}/convite`, null, A.ck);
  const t2 = r.j.convite;
  r = await http('POST', '/api/convites/' + t1, null, E.ck);
  confere(t2 !== t1 && r.s === 404, 'token novo invalida o antigo');
  await http('DELETE', `/api/grupos/${g4.id}/convite`, null, A.ck);
  r = await http('POST', '/api/convites/' + t2, null, E.ck);
  confere(r.s === 404, 'convite revogado não entra');
  r = await http('POST', '/api/convites/' + t2);
  confere(r.s === 401, 'convite sem sessão: 401');


  // --- P1: encaminhar e favoritar ------------------------------------------------
  secao('P1  encaminhar e favoritar mensagens');
  const wf = await abreWs(A.ck);
  envia(wf, { type: 'join', conversa: dm.id });
  await espera(300);
  // Sent again after a reconnection: the server keeps only one.
  for (let i = 0; i < 2; i++) { envia(wf, { type: 'chat', text: 'uma vez so', nonce: 'abc' }); await espera(100); }
  confere(todos(wf, 'chat', m => m.text === 'uma vez so').length === 1 && todos(wf, 'chat-ok', m => m.nonce === 'abc').length === 2, 'mensagem repetida (mesmo nonce) entra uma vez e é confirmada nas duas');
  envia(wf, { type: 'chat', text: 'mensagem para encaminhar' });
  await espera(300);
  const original = primeiro(wf, 'chat', m => m.text === 'mensagem para encaminhar');
  confere(!!original, 'mensagem original chegou');
  r = await http('POST', `/api/conversas/${g4.id}/encaminhar`, { origem: dm.id, mensagem: original.id, extra: 'olha isso' }, A.ck);
  confere(r.s === 200, 'encaminhar para outra conversa (200)');
  r = await http('POST', `/api/conversas/${g4.id}/encaminhar`, { origem: dm.id, mensagem: 'nao-existe' }, A.ck);
  confere(r.s === 404, 'encaminhar mensagem inexistente (404)');
  r = await http('POST', `/api/conversas/${g4.id}/encaminhar`, { origem: dm.id, mensagem: original.id }, C.ck);
  confere(r.s === 404, 'não-membro não encaminha (404)');
  const wg = await abreWs(B.ck);
  envia(wg, { type: 'join', conversa: g4.id });
  await espera(400);
  const histFwd = primeiro(wg, 'chat-history');
  const enc = histFwd && histFwd.messages.find(m => m.fwd);
  confere(enc && enc.text === 'mensagem para encaminhar' && enc.fwd.nome === 'ana' && enc.name === 'ana', 'histórico traz a encaminhada com o autor original');
  confere(histFwd && histFwd.messages.some(m => m.text === 'olha isso' && !m.fwd), 'mensagem opcional vem como texto comum');
  r = await http('POST', '/api/favoritos', { conversa: dm.id, mensagem: original.id }, A.ck);
  confere(r.s === 200, 'favoritar (200)');
  await http('POST', '/api/favoritos', { conversa: dm.id, mensagem: original.id }, A.ck);
  r = await http('GET', '/api/favoritos', null, A.ck);
  confere(r.s === 200 && r.j.favoritos.length === 1 && r.j.favoritos[0].texto === 'mensagem para encaminhar', 'favorito listado, sem duplicar');
  r = await http('GET', '/api/favoritos', null, B.ck);
  confere(r.s === 200 && r.j.favoritos.length === 0, 'favorito é por pessoa');
  r = await http('POST', '/api/favoritos', { conversa: dm.id, mensagem: original.id }, C.ck);
  confere(r.s === 404, 'não-membro não favorita (404)');
  r = await http('DELETE', `/api/favoritos/${dm.id}/${original.id}`, null, A.ck);
  r = await http('GET', '/api/favoritos', null, A.ck);
  confere(r.j.favoritos.length === 0, 'desfavoritar remove');
  wf.close(); wg.close();

  // --- Older messages and search -------------------------------------------------
  secao('P1b mensagens antigas e busca');
  for (let i = 0; i < 30; i++) {
    await http('POST', `/api/conversas/${g4.id}/encaminhar`, { origem: dm.id, mensagem: original.id, extra: `linha numero ${i}` }, A.ck);
  }
  const wo = await abreWs(A.ck);
  envia(wo, { type: 'join', conversa: g4.id });
  await espera(400);
  const h1 = primeiro(wo, 'chat-history');
  confere(h1 && h1.messages.length === 50 && h1.more === true, 'entrada traz as 50 últimas e avisa que há mais');
  const rota = `/api/conversas/${g4.id}/mensagens`;
  r = await http('GET', `${rota}?antes=${h1.messages[0].id}`, null, A.ck);
  const antigas = r.j.mensagens;
  confere(r.s === 200 && antigas.length > 0 && r.j.mais === false, 'página anterior chega ao começo');
  confere(!antigas.some(m => h1.messages.some(x => x.id === m.id)), 'página anterior não repete mensagem');
  confere(antigas[antigas.length - 1].ts <= h1.messages[0].ts, 'página anterior termina antes da primeira da tela');
  const alvoAntigo = antigas.find(m => m.text === 'linha numero 0');
  r = await http('GET', `${rota}?antes=${h1.messages[0].id}&desde=${alvoAntigo.id}`, null, A.ck);
  confere(r.s === 200 && r.j.mensagens.some(m => m.id === alvoAntigo.id)
    && r.j.mensagens[r.j.mensagens.length - 1].id === antigas[antigas.length - 1].id, 'pular até uma mensagem traz tudo no meio');
  r = await http('GET', `${rota}?busca=${encodeURIComponent('NUMERO 0')}`, null, A.ck);
  confere(r.s === 200 && r.j.mensagens.length === 1 && r.j.mensagens[0].id === alvoAntigo.id, 'busca acha mensagem fora da tela');
  r = await http('GET', `${rota}?antes=nao-existe`, null, A.ck);
  confere(r.s === 404, 'página a partir de mensagem inexistente (404)');
  r = await http('GET', `${rota}?busca=linha`, null, C.ck);
  confere(r.s === 404, 'quem não é membro não lê (404)');
  envia(wo, { type: 'chat-react', id: alvoAntigo.id, emoji: '👍' });
  await espera(300);
  r = await http('GET', `${rota}?busca=${encodeURIComponent('numero 0')}`, null, A.ck);
  confere(!!r.j.mensagens[0].reactions['👍'], 'reagir a mensagem antiga fica gravado');

  // Search filters.
  const acha = async busca => (await http('GET', `${rota}?busca=${encodeURIComponent(busca)}`, null, A.ck)).j.mensagens;
  const autor = alvoAntigo.uid;
  const login = [A, B].find(x => x.uid === autor).usuario;
  confere((await acha(`de:${login} numero 0`)).length === 1 && (await acha(`de:${login}`)).every(m => m.uid === autor), 'busca com de:');
  confere(!(await acha('de:ninguem numero 0')).length && !(await acha('tem:link')).length, 'filtro que não casa não acha nada');
  envia(wo, { type: 'chat', text: `olha @${login} https://example.com` });
  await espera(300);
  confere((await acha('tem:link')).length === 1 && (await acha(`menciona:${login} olha`)).length === 1, 'busca com tem: e menciona:');

  r = await http('GET', `${rota}?busca=linha&ordem=antigas`, null, A.ck);
  confere(r.j.mensagens[0].id === alvoAntigo.id && r.j.mensagens.length === 30 && r.j.mais === false, 'busca a partir das mais antigas');

  // Pinned messages.
  const rotaFix = rota.replace(/mensagens$/, 'fixadas');
  const fixadas = async () => (await http('GET', rotaFix, null, A.ck)).j.mensagens;
  confere(!(await fixadas()).length, 'nenhuma fixada no começo');
  const outra = (await acha('tem:link'))[0];
  envia(wo, { type: 'chat-pin', id: alvoAntigo.id });
  envia(wo, { type: 'chat-pin', id: alvoAntigo.id });
  envia(wo, { type: 'chat-pin', id: outra.id });
  await espera(400);
  let fx = await fixadas();
  confere(fx.length === 2 && fx[0].id === outra.id && fx[1].text === 'linha numero 0', 'guarda várias, a última primeiro');
  const avisoFix = todos(wo, 'sistema').filter(m => m.sys === 'fixou');
  confere(avisoFix.length === 2 && avisoFix[0].alvo === alvoAntigo.id, 'fixar avisa na conversa, uma vez por mensagem');
  envia(wo, { type: 'chat-pin', id: outra.id, fixa: false });
  await espera(300);
  confere((await fixadas()).length === 1 && primeiro(wo, 'chat-pin') && todos(wo, 'chat-pin').at(-1).ids.join() === alvoAntigo.id, 'desafixar tira só aquela');
  r = await http('GET', rotaFix, null, C.ck);
  confere(r.s === 404, 'quem não é membro não vê as fixadas (404)');
  wo.close();

  // --- P3: status personalizado --------------------------------------------------
  secao('P3  status personalizado');
  const wsc = await abreWs(B.ck);
  envia(wsc, { type: 'avisos' });
  await espera(300);
  r = await http('POST', '/api/status-custom', { texto: 'codando', emoji: '💻', minutos: 60 }, A.ck);
  confere(r.s === 200 && r.j.statusCustom && r.j.statusCustom.texto === 'codando' && r.j.statusCustom.ate > Date.now(), 'define status com prazo');
  await espera(300);
  confere(!!primeiro(wsc, 'status-custom-amigo', m => m.uid === A.uid && m.statusCustom && m.statusCustom.emoji === '💻'), 'amigo recebe o aviso');
  r = await http('GET', '/api/perfil/' + A.usuario, null, B.ck);
  confere(r.j.statusCustom && r.j.statusCustom.texto === 'codando', 'cartão do perfil traz o status');
  r = await http('POST', '/api/status-custom', { texto: 'abc', emoji: 'xx', minutos: 7 }, A.ck);
  confere(r.s === 200 && r.j.statusCustom.emoji === '' && r.j.statusCustom.ate === null, 'emoji com letra é descartado; prazo desconhecido = sem prazo');
  r = await http('POST', '/api/status-custom', { texto: '', emoji: '' }, A.ck);
  r = await http('GET', '/api/perfil/' + A.usuario, null, B.ck);
  confere(!r.j.statusCustom, 'vazio limpa o status');
  r = await http('POST', '/api/status-custom', { texto: 'x' });
  confere(r.s === 401, 'sem sessão: 401');
  wsc.close();

  // --- P4: Wordle ----------------------------------------------------------------
  secao('P4  Wordle (palavra do dia no servidor)');
  // O Wordle é só de grupos: um grupo novo de A e B (C fica de fora).
  r = await http('POST', '/api/grupos', { membros: [B.uid] }, A.ck);
  const gw4 = r.j.conversa;
  r = await http('POST', `/api/conversas/${dm.id}/wordle`, null, A.ck);
  confere(r.s === 400, 'Wordle em conversa direta recusado (400)');
  r = await http('POST', '/api/wordle/tentar', { palavra: 'crate', dia: '99999_r7' }, A.ck);
  confere(r.s === 400 && r.j.codigo === 'rodada', 'rodada inventada recusada (400)');
  r = await http('GET', '/api/wordle', null, A.ck);
  confere(r.s === 200 && r.j.max === 6 && r.j.tentativas.length === 0 && r.j.resposta === undefined, 'estado inicial sem resposta');
  r = await http('POST', '/api/wordle/tentar', { palavra: 'abc' }, A.ck);
  confere(r.s === 400 && r.j.codigo === 'curta', 'palavra curta recusada');
  r = await http('POST', '/api/wordle/tentar', { palavra: 'qqqqq' }, A.ck);
  confere(r.s === 400 && r.j.codigo === 'invalida', 'palavra fora da lista recusada');
  // A resposta do teste é "crane" (WORDLE_PALAVRA no servidor).
  r = await http('POST', '/api/wordle/tentar', { palavra: 'crate' }, A.ck);
  confere(r.s === 200 && r.j.tentativas[0].cores === 'gggxg' && !r.j.fim, 'cores: crate contra crane = gggxg');
  r = await http('POST', '/api/wordle/tentar', { palavra: 'eager' }, A.ck);
  confere(r.s === 200 && /^[gyx]{5}$/.test(r.j.tentativas[1].cores), 'segunda tentativa devolve cores');
  r = await http('GET', '/api/wordle', null, B.ck);
  confere(r.j.tentativas.length === 0, 'estado é por pessoa');
  const gw = await http('POST', `/api/conversas/${gw4.id}/wordle`, null, A.ck);
  confere(gw.s === 200 && gw.j.existia === false, 'cria a mensagem do Wordle na conversa');
  r = await http('POST', `/api/conversas/${gw4.id}/wordle`, null, B.ck);
  confere(r.s === 200 && r.j.existia === true && r.j.id === gw.j.id, 'repetir /wordle reaproveita a mensagem do dia');
  r = await http('GET', `/api/conversas/${gw4.id}/wordle`, null, B.ck);
  confere(r.s === 200 && r.j.hoje.length === 1 && r.j.hoje[0].cores.length === 2 && JSON.stringify(r.j).indexOf('crate') < 0, 'grupo mostra só cores, nunca as letras');
  r = await http('POST', `/api/conversas/${gw4.id}/wordle`, null, C.ck);
  confere(r.s === 404, 'não-membro não mexe no Wordle da conversa (404)');
  const wgB = await abreWs(B.ck);
  envia(wgB, { type: 'join', conversa: gw4.id, espectador: true });
  await espera(300);
  r = await http('POST', '/api/wordle/tentar', { palavra: 'crane' }, A.ck);
  await espera(300);
  confere(primeiro(wgB, 'wordle-grupo', m => m.dia === r.j.dia) && !JSON.stringify(todos(wgB, 'wordle-grupo')).includes('crane'),
    'quem está no grupo é avisado da jogada (sem a palavra)');
  wgB.close();
  confere(r.s === 200 && r.j.fim === 'ganhou' && r.j.resposta === 'crane', 'acertar encerra e revela a resposta');
  r = await http('POST', '/api/wordle/tentar', { palavra: 'crate' }, A.ck);
  confere(r.s === 409 && r.j.codigo === 'fim', 'depois de terminar não aceita mais tentativa');
  r = await http('GET', `/api/conversas/${gw4.id}/wordle`, null, B.ck);
  confere(r.j.streak >= 1, 'sequência do grupo conta o dia de hoje');

  // --- P7: soundboard (volume do emissor viaja no evento) -----------------------
  secao('P7  soundboard');
  const ws1 = await abreWs(A.ck), ws2 = await abreWs(B.ck);
  envia(ws1, { type: 'join', conversa: dm.id });
  envia(ws2, { type: 'join', conversa: dm.id });
  await espera(400);
  envia(ws1, { type: 'som', id: 'buzina', vol: 25 });
  await espera(300);
  confere(primeiro(ws2, 'som', m => m.id === 'buzina') && primeiro(ws2, 'som').vol === 25, 'o outro ouve o som com o volume de quem soltou');
  await espera(2100);
  envia(ws1, { type: 'som', id: 'pop', vol: 999 });
  await espera(300);
  confere(primeiro(ws2, 'som', m => m.id === 'pop').vol === 100, 'volume acima de 100 é limitado a 100');
  await espera(2100);
  envia(ws1, { type: 'som', id: 'laser' });
  await espera(300);
  confere(primeiro(ws2, 'som', m => m.id === 'laser').vol === 40, 'sem volume: usa o padrão (40)');
  ws1.close(); ws2.close();

  // --- Reconnecting: the old connection leaves at once --------------------------
  secao('Reconexão: a conexão velha sai na hora');
  const r1 = await abreWs(A.ck), r2 = await abreWs(B.ck);
  envia(r1, { type: 'join', conversa: dm.id });
  envia(r2, { type: 'join', conversa: dm.id });
  await espera(300);
  const idA = primeiro(r1, 'room-info').id, idB = primeiro(r2, 'room-info').id;
  const r3 = await abreWs(A.ck), r4 = await abreWs(A.ck);
  envia(r3, { type: 'join', conversa: dm.id, antes: idA });
  await espera(300);
  confere(!primeiro(r3, 'room-info').peers.some(p => p.id === idA), 'quem volta não encontra a si mesmo na sala');
  confere(!!primeiro(r2, 'peer-left', m => m.id === idA) && r1.fechou !== null, 'os outros veem a conexão velha sair');
  envia(r4, { type: 'join', conversa: dm.id, antes: idB });
  await espera(300);
  confere(r2.fechou === null, 'não dá para derrubar a conexão de outra pessoa');
  for (const w of [r2, r3, r4]) w.close();
  await espera(200);

  // --- P9: perfil com jogos, insígnias, amigos em comum e mural -----------------
  secao('P9  perfil: jogos, insígnias, mural');
  // Amizade A-D só aqui no fim: C e D passam a ter A em comum.
  const amA = await abreWs(A.ck), amD = await abreWs(D.ck);
  for (const w of [amA, amD]) envia(w, { type: 'avisos' });
  await espera(200);
  await http('POST', '/api/amigos/pedir', { usuario: D.usuario }, A.ck);
  await espera(100);
  confere(primeiro(amD, 'amizade')?.caso === 'pedido' && primeiro(amD, 'amizade').nome === A.nome && !primeiro(amA, 'amizade'), 'pedido de amizade avisa na hora só quem recebeu');
  await http('POST', '/api/amigos/responder', { uid: A.uid, aceita: true }, D.ck);
  await espera(100);
  confere(primeiro(amA, 'amizade')?.caso === 'aceita', 'pedido aceito avisa quem pediu');
  r = await http('GET', '/api/perfil/' + D.usuario, null, C.ck);
  confere(r.s === 200 && r.j.mutuos.length === 1 && r.j.mutuos[0].uid === A.uid, 'amigos em comum aparecem (Ana é amiga de Cai e de Duda)');
  await http('POST', '/api/amigos/remover', { uid: D.uid }, A.ck);
  await http('POST', '/api/amigos/remover', { uid: D.uid }, A.ck);
  await espera(100);
  confere(todos(amD, 'amizade', m => m.caso === 'mudou').length === 1, 'desfazer amizade avisa uma vez; de quem não é amigo, nenhuma');
  amA.close(); amD.close();
  r = await http('GET', '/api/perfil/' + A.usuario, null, B.ck);
  confere(r.s === 200 && r.j.amigoDeMim === true && r.j.jogos.some(j => j.nome === 'Jogo de Teste' && j.dias === 1), 'amigo vê a coleção de jogos (jogo detectado antes entrou)');
  confere(Array.isArray(r.j.insignias) && Array.isArray(r.j.mutuos), 'perfil traz insígnias e amigos em comum');
  r = await http('GET', '/api/perfil/' + A.usuario, null, D.ck);
  confere(r.s === 200 && r.j.amigoDeMim === false && r.j.jogos.length === 0 && r.j.mutuos.length === 0, 'quem não é amigo não vê jogos nem amigos em comum');
  r = await http('GET', '/api/perfil/' + A.usuario, null, A.ck);
  confere(r.j.amigoDeMim === true && r.j.mutuos.length === 0, 'no próprio perfil não há "amigos em comum"');
  r = await http('POST', '/api/mural/' + A.usuario, { texto: '  oi   do   B  ' }, B.ck);
  confere(r.s === 200 && r.j.recados[0].texto === 'oi do B' && r.j.recados[0].de === B.uid, 'amigo deixa recado e o texto é normalizado');
  const idRecado = r.j.recados[0].id;
  r = await http('POST', '/api/mural/' + A.usuario, { texto: 'de novo' }, B.ck);
  confere(r.s === 429, 'dois recados seguidos do mesmo autor: 429');
  r = await http('POST', '/api/mural/' + A.usuario, { texto: 'intruso' }, D.ck);
  confere(r.s === 403, 'quem não é amigo não escreve no mural (403)');
  r = await http('GET', '/api/mural/' + A.usuario, null, D.ck);
  confere(r.s === 403, 'quem não é amigo não lê o mural (403)');
  r = await http('GET', '/api/mural/' + A.usuario, null, A.ck);
  confere(r.s === 200 && r.j.recados.length === 1, 'o dono lê o próprio mural');
  r = await http('POST', '/api/mural/' + A.usuario, { texto: '   ' }, A.ck);
  confere(r.s === 400, 'recado vazio é recusado');
  r = await http('DELETE', `/api/mural/${A.usuario}/${idRecado}`, null, D.ck);
  confere(r.s === 403, 'estranho não apaga recado');
  r = await http('DELETE', `/api/mural/${A.usuario}/${idRecado}`, null, A.ck);
  confere(r.s === 200 && r.j.recados.length === 0, 'o dono do mural apaga recado');
  r = await http('GET', '/api/mural/' + A.usuario);
  confere(r.s === 401, 'mural sem sessão: 401');

  // --- limpeza -----------------------------------------------------------------
  for (const c of Object.values(av)) c.close();
  for (const c of [...contas, E]) await http('POST', '/api/conta/apagar', { senha: 'senha-de-teste-123' }, c.ck);

  console.log(`\n${total - falhas}/${total} checagens OK`);
  process.exit(falhas ? 1 : 0);
}

main().catch(e => { console.error('Erro no teste:', e); process.exit(1); });
