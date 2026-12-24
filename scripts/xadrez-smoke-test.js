#!/usr/bin/env node
// Chess on the server. Start it with XADREZ_MINUTO_MS=700 and run:
//   NODE_PATH=<folder>/node_modules node scripts/xadrez-smoke-test.js http://localhost:8099
const WebSocket = require('ws');
const base = (process.argv[2] || 'http://localhost:8099').replace(/\/$/, '');
if (!/^http:\/\/(localhost|127\.0\.0\.1)(:|$)/.test(base)) { console.error('Só contra servidor local.'); process.exit(1); }

let total = 0, falhas = 0;
const confere = (cond, nome) => { total++; if (!cond) falhas++; console.log((cond ? '  OK  ' : '  FALHOU  ') + nome); };
const espera = ms => new Promise(r => setTimeout(r, ms));
async function http(metodo, caminho, corpo, ck) {
  const r = await fetch(base + caminho, { method: metodo, headers: { 'Content-Type': 'application/json', ...(ck ? { Cookie: ck } : {}) }, body: corpo ? JSON.stringify(corpo) : undefined });
  return { s: r.status, j: await r.json().catch(() => null), h: r.headers };
}
const sufixo = Math.random().toString(36).slice(2, 7);
async function conta(nome) {
  const usuario = nome.toLowerCase() + sufixo;
  const r = await http('POST', '/api/conta/criar', { usuario, senha: 'senha-de-teste-123', nome });
  const ck = (r.h.get('set-cookie') || '').split(';')[0];
  return { usuario, nome, ck, uid: (await http('GET', '/api/perfil/' + usuario, null, ck)).j.uid };
}
const abre = (ck, primeira) => new Promise((ok, erro) => {
  const w = new WebSocket(base.replace('http', 'ws'), { headers: { Cookie: ck } });
  w.msgs = [];
  w.on('message', d => w.msgs.push(JSON.parse(d)));
  w.on('open', () => { w.send(JSON.stringify(primeira)); ok(w); });
  w.on('error', erro);
});

async function main() {
  const A = await conta('Ana'), B = await conta('Bia'), C = await conta('Cai'), D = await conta('Duda');
  for (const p of [B, C]) { await http('POST', '/api/amigos/pedir', { usuario: p.usuario }, A.ck); await http('POST', '/api/amigos/responder', { uid: A.uid, aceita: true }, p.ck); }
  const g = (await http('POST', '/api/grupos', { membros: [B.uid, C.uid] }, A.ck)).j.conversa;
  const wb = await abre(B.ck, { type: 'avisos' }), sala = await abre(C.ck, { type: 'join', conversa: g.id, espectador: true });
  await espera(200);
  const nova = (quem, extra) => http('POST', `/api/conversas/${g.id}/xadrez`, { cor: 'brancas', minutos: 0, incremento: 0, ...extra }, quem.ck);
  const age = (quem, id, acao, mais) => http('POST', `/api/xadrez/${id}`, { acao, ...mais }, quem.ck);
  // Plays a list of moves, alternating A (white) and B.
  const joga = async (id, lances, de = 0) => {
    let r;
    for (let i = 0; i < lances.length; i++) r = await age((de + i) % 2 ? B : A, id, 'lance', { lance: lances[i], n: de + i });
    return r;
  };
  const comeca = async (extra) => { const id = (await nova(A, extra)).j.partida.id; await age(B, id, 'entrar'); return id; };

  confere((await http('POST', `/api/conversas/${g.id}/xadrez`, { cor: 'brancas', minutos: 0, incremento: 0 })).s === 401, 'sem sessão: 401');
  confere((await nova(D)).s === 404, 'quem não é da conversa não cria partida');
  confere((await nova(A, { minutos: 7 })).s === 400 && (await nova(A, { cor: 'azul' })).s === 400 && (await nova(A, { incremento: 99 })).s === 400, 'opções inválidas: 400');

  let r = await nova(A);
  const id = r.j.partida.id;
  confere(r.s === 200 && r.j.partida.brancas.uid === A.uid && r.j.partida.pretas === null, 'partida criada esperando alguém');
  await espera(150);
  confere(sala.msgs.some(m => m.type === 'chat' && m.app === 'xadrez' && m.xadrez.id === id), 'o convite aparece na conversa');
  confere(wb.msgs.some(m => m.type === 'mensagem' && /xadrez/.test(m.previa)), 'os membros são avisados');
  confere((await http('GET', `/api/xadrez/${id}`, null, D.ck)).s === 404, 'quem não é da conversa não vê a partida');
  confere((await age(A, id, 'lance', { lance: 'e2e4', n: 0 })).s === 409, 'não se joga sem adversário');
  confere((await age(A, id, 'entrar')).s === 409, 'não se joga contra si mesmo');
  r = await age(B, id, 'entrar');
  confere(r.s === 200 && r.j.partida.pretas.uid === B.uid, 'a segunda pessoa entra');
  confere((await age(C, id, 'entrar')).s === 409, 'a terceira só assiste');
  confere((await age(B, id, 'lance', { lance: 'e7e5', n: 0 })).s === 409, 'fora da vez é recusado');
  confere((await age(A, id, 'lance', { lance: 'e2e5', n: 0 })).s === 409 && (await age(A, id, 'lance', { lance: 'xx', n: 0 })).s === 409, 'lance impossível é recusado');
  confere((await age(C, id, 'lance', { lance: 'e2e4', n: 0 })).s === 409 && (await age(C, id, 'desistir')).s === 409, 'quem assiste não mexe');
  r = await joga(id, ['e2e4', 'e7e5', 'f1c4', 'b8c6', 'd1h5']);
  confere(r.s === 200 && r.j.partida.lances.length === 5, 'lances aceitos');
  confere((await age(A, id, 'lance', { lance: 'd1h5', n: 4 })).s === 409, 'lance repetido (rede) não conta duas vezes');
  await espera(100);
  confere(wb.msgs.filter(m => m.type === 'xadrez' && m.lance).length === 5, 'cada lance chega ao vivo');
  r = await joga(id, ['g8f6', 'h5f7'], 5);
  confere(r.j.partida.fim && r.j.partida.fim.motivo === 'mate' && r.j.partida.fim.vencedor === 0, 'xeque-mate acaba a partida');
  confere(r.j.partida.placar.join() === '1,0', 'placar entre os dois');
  confere((await age(B, id, 'lance', { lance: 'e8f7', n: 7 })).s === 409, 'depois do fim nada muda');

  await age(A, id, 'revanche');
  confere((await age(C, id, 'revanche')).s === 409, 'revanche só entre os dois');
  r = await age(B, id, 'revanche');
  const r2 = (await http('GET', `/api/xadrez/${r.j.partida.proxima}`, null, A.ck)).j.partida;
  confere(r2.brancas.uid === B.uid && r2.pretas.uid === A.uid && r2.placar.join() === '0,1', 'revanche troca as cores e leva o placar');
  await age(A, r2.id, 'desistir');

  let p = await comeca();
  r = await joga(p, ['g1f3', 'g8f6', 'g2g3', 'g7g6', 'f1g2', 'f8g7', 'e1g1']);
  confere(r.s === 200, 'roque');
  await age(B, p, 'empate');
  r = await age(A, p, 'empate');
  confere(r.j.partida.fim.motivo === 'acordo' && r.j.partida.fim.vencedor === null, 'empate por acordo');
  p = await comeca();
  r = await joga(p, ['e2e4', 'a7a6', 'e4e5', 'd7d5', 'e5d6']);
  confere(r.s === 200, 'en passant');
  r = await joga(p, ['a6a5', 'd6c7', 'a5a4', 'c7b8q'], 5);
  confere(r.s === 200 && r.j.partida.lances[8] === 'c7b8q', 'promoção');
  await age(A, p, 'empate');
  r = await age(B, p, 'recusar-empate');
  confere(r.s === 200 && r.j.partida.empate === null, 'empate recusado');
  r = await age(B, p, 'desistir');
  confere(r.j.partida.fim.motivo === 'desistencia' && r.j.partida.fim.vencedor === 0, 'desistência dá a vitória à outra pessoa');
  p = await comeca();
  r = await joga(p, ['g1f3', 'g8f6', 'f3g1', 'f6g8', 'g1f3', 'g8f6', 'f3g1', 'f6g8']);
  confere(r.j.partida.fim && r.j.partida.fim.motivo === 'repeticao', 'três vezes a mesma posição empata');

  p = await comeca({ minutos: 1, incremento: 1 });
  r = await joga(p, ['e2e4', 'e7e5']);
  confere(r.j.partida.corre && r.j.partida.tempo.every((t) => t > 600 && t <= 700), 'o relógio só corre depois do primeiro lance de cada um');
  await espera(200);
  r = await age(A, p, 'lance', { lance: 'g1f3', n: 2 });
  confere(r.j.partida.tempo[0] > 1300 && r.j.partida.tempo[0] < 1550, 'tempo gasto sai e o incremento entra');
  await espera(900);
  r = await http('GET', `/api/xadrez/${p}`, null, A.ck);
  confere(r.j.partida.fim && r.j.partida.fim.motivo === 'tempo' && r.j.partida.fim.vencedor === 0, 'tempo esgotado encerra sozinho');
  confere(wb.msgs.some(m => m.type === 'xadrez' && m.partida.id === p && m.partida.fim), 'o fim por tempo é avisado');

  p = (await nova(A)).j.partida.id;
  const outra = (await nova(A)).j.partida.id;
  confere((await http('GET', `/api/xadrez/${p}`, null, A.ck)).j.partida.fim.motivo === 'cancelada', 'convite novo cancela o que ninguém aceitou');
  confere((await age(B, outra, 'cancelar')).s === 409 && (await age(A, outra, 'cancelar')).s === 200, 'só quem convidou cancela');
  r = await http('GET', `/api/conversas/${g.id}/xadrez`, null, B.ck);
  const lista = r.j.partidas;
  confere(lista.some(x => x.id === id) && !lista.some(x => x.fim && x.fim.motivo === 'cancelada'), 'o salão lista as partidas, sem os convites cancelados');
  confere(lista.findIndex(x => x.fim) >= lista.filter(x => !x.fim).length, 'as abertas vêm antes das encerradas');
  const w2 = await abre(C.ck, { type: 'join', conversa: g.id, espectador: true });
  await espera(300);
  const hist = w2.msgs.find(m => m.type === 'chat-history').messages.filter(m => m.app === 'xadrez');
  const w3 = await abre(B.ck, { type: 'join', conversa: g.id, espectador: true });
  await espera(200);
  w3.send(JSON.stringify({ type: 'xadrez-state', active: true }));
  await espera(200);
  confere(w2.msgs.some(m => m.type === 'xadrez-state' && m.active === true), 'quem abre o xadrez aparece para os outros');
  confere(hist.length > 5 && hist.find(m => m.xadrez.id === id).xadrez.fim.motivo === 'mate', 'o histórico traz as partidas como estão');
  await http('DELETE', `/api/grupos/${g.id}`, null, A.ck);
  confere((await http('GET', `/api/xadrez/${id}`, null, A.ck)).s === 404, 'apagar o grupo apaga as partidas');

  console.log(`\n${total - falhas}/${total} checagens OK`);
  process.exit(falhas ? 1 : 0);
}
main().catch(e => { console.error('Erro no teste:', e); process.exit(1); });
