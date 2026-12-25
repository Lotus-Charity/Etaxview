'use strict';
const $ = s => document.querySelector(s), G = x => window.ipc.postMessage(JSON.stringify(x));
const el = (t, p = {}, ...c) => { const e = Object.assign(document.createElement(t), p); e.append(...c); return e; };
let tep = [], dang = -1, zoom = 0, css = '', nhacT;
const cur = () => tep[dang];

const CSS_THEM = `:host{all:initial}.nd{font:12pt "Times New Roman","Liberation Serif",Tinos,serif;color:#000}
tr,thead,tfoot{break-inside:avoid}
.ky{border-top:1px solid #c0c0c0;margin-top:14px;padding-top:8px;font:14px Arial,"Liberation Sans",sans-serif;break-inside:avoid}
.ky div{display:flex;gap:8px;margin:6px 0}.ky div:before{content:"";flex:none;width:11px;height:11px;border-radius:50%;margin-top:3px;background:#1b8a4b}
.ky .t0{color:#146c3a}.ky .t1{color:#8f5b00}.ky .t1:before{background:#d98a00}.ky .t2{color:#b3261e}.ky .t2:before{background:#b3261e}
.itax-cay{font:14px "Segoe UI",Ubuntu,Arial,sans-serif}.itax-cay b{font-weight:600}.itax-cay i{color:#5a6772;font-size:12px}
.itax-cay .nhom>div{margin-left:18px;border-left:1px solid #d5dbe0;padding-left:12px}.itax-cay .nhom{margin:5px 0}
.itax-cay .la{display:flex;gap:10px;padding:2px 0}.itax-cay .la b{font-weight:400;color:#40505c;flex:none}.itax-cay .la b:after{content:":"}.itax-cay .la span{overflow-wrap:anywhere}
@media print{.ky.phu{display:none}}`;

function kyHtml(d, phu) {
  const k = el('div', { className: 'ky' + (phu ? ' phu' : '') });
  for (const s of d.ky) {
    let t = 'Ký điện tử bởi: ' + s.ten + (s.chuc ? ' - Chức vụ: ' + s.chuc : '') + '.';
    if (s.ngay) t += ' Ngày ký: ' + s.ngay + '.';
    if (s.tt) t += ' ' + s.msg + '.';
    k.append(el('div', { className: 't' + s.tt }, t));
  }
  return k;
}
function dungTrang(d) {
  d.tr = d.phan.map((p, i) => {
    const r = p.ngang ? 1262 : 892, s = el('section', { className: 'trang' + (p.ngang ? ' ngang' : '') });
    s.style.setProperty('--rong', r + 'px');
    const sh = s.attachShadow({ mode: 'open' }), st = el('style'), nd = el('div', { className: 'nd' });
    st.textContent = css + CSS_THEM;
    nd.innerHTML = p.html;
    sh.append(st, nd);
    if (d.ky.length) sh.append(kyHtml(d, i > 0));
    p.html = null;
    return s;
  });
}
function capKy(d) {
  d.tr.forEach(s => { const k = s.shadowRoot.querySelector('.ky'); if (k) k.replaceWith(kyHtml(d, k.classList.contains('phu'))); });
}
function tyle() {
  const d = cur(); if (!d) return;
  const s = d.tr[d.p]; s.style.setProperty('--z', 1);
  const w = Math.max(s.offsetWidth, s.scrollWidth), vua = Math.min(1.5, Math.max(.4, ($('#khung').clientWidth - 46) / w));
  const z = zoom || Math.min(vua, 1.15);
  s.style.setProperty('--z', z); $('#tl').textContent = Math.round(z * 100) + '%'; d.z = z;
}
function ve() {
  document.body.classList.toggle('co', !!cur());
  const T = $('#tep'), M = $('#muc'), B = $('#bao'), d = cur();
  T.replaceChildren(...tep.map((t, i) => {
    const a = el('button', { title: t.duong, onclick: () => chon(i) }, el('span', { textContent: t.file }));
    return el('div', { className: i === dang ? 'dang' : '' }, a, el('button', { className: 'x', title: 'Đóng (Ctrl+W)', textContent: '×', onclick: () => dong(i) }));
  }));
  if (!d) { document.title = 'Xem Hồ Sơ Thuế'; G({ c: 'ten', t: document.title }); $('#trang').replaceChildren(); B.replaceChildren(); return; }
  M.replaceChildren(...d.phan.map((p, i) => el('button', { textContent: p.id, title: p.ten, className: i === d.p ? 'dang' : '', onclick: () => phan(i) })));
  B.replaceChildren(...d.cb.map(t => el('p', { textContent: t })));
  veKy(d);
  document.title = d.ten + ' - ' + d.file; G({ c: 'ten', t: document.title });
}
function veKy(d) {
  const k = $('#ky'), n = d.ky.length, tt = Math.max(...d.ky.map(s => s.tt), 0);
  k.className = 'can ' + (n ? (d.doi ? '' : 't' + tt) : '');
  k.replaceChildren(el('i'), !n ? 'Không có chữ ký số' : d.doi ? 'Đang kiểm tra chữ ký…' : tt === 0 ? n + ' chữ ký hợp lệ' : tt === 1 ? 'Chữ ký cần lưu ý' : 'Chữ ký không hợp lệ');
}
function chon(i) {
  dang = i; const d = cur();
  if (d) $('#trang').replaceChildren(...d.tr);
  ve(); if (d) phan(d.p);
}
function phan(i) {
  const d = cur(); d.p = i;
  d.tr.forEach((s, k) => s.classList.toggle('dang', k === i));
  [...$('#muc').children].forEach((b, k) => b.classList.toggle('dang', k === i));
  $('#khung').scrollTo(0, 0); tyle();
}
function dong(i) {
  G({ c: 'dong', id: tep[i].id }); tep.splice(i, 1);
  chon(tep.length ? Math.min(dang > i ? dang - 1 : dang, tep.length - 1) : -1);
}
function nhac(t, loi, nut) {
  const n = $('#nhac'); n.className = 'hien' + (loi ? ' loi' : '');
  n.replaceChildren(el('span', { textContent: t }), ...(nut || []), el('button', { textContent: 'Đóng', onclick: () => n.className = '' }));
  clearTimeout(nhacT); nhacT = setTimeout(() => n.className = '', loi ? 12000 : 9000);
}

/* Chuẩn bị bản in: ds = chỉ số các phần; cùng khổ bề rộng in được của A4 với lề 8 mm. */
window.itaxIn = (ds) => {
  const d = cur(); if (!d) return;
  d.tr.forEach((s, i) => {
    const co = ds.includes(i), z = s.style.getPropertyValue('--z') || 1, hien = s.classList.contains('dang');
    s.classList.toggle('in', co); s.classList.toggle('cuoi', i === ds[ds.length - 1]);
    if (!co) return;
    s.classList.add('dang'); s.style.setProperty('--z', 1);
    const w = Math.max(s.offsetWidth, s.scrollWidth) - 60;
    s.classList.toggle('dang', hien); s.style.setProperty('--z', z);
    s.style.setProperty('--rin', w + 'px');
    s.style.setProperty('--zin', (d.phan[i].ngang ? 1058 : 730) / w);
  });
};
function xuat(c) {
  const d = cur(); if (!d) return;
  const lam = ds => {
    window.itaxIn(ds);
    const nhom = []; ds.forEach(i => { const n = d.phan[i].ngang, l = nhom[nhom.length - 1]; l && l.ngang === n ? l.ds.push(i) : nhom.push({ ngang: n, ds: [i] }); });
    G({ c, id: d.id, ten: d.file.replace(/\.xml$/i, ''), nhom });
  };
  const tat = d.phan.map((_, i) => i);
  if (tat.length === 1) return lam(tat);
  hop(c === 'pdf' ? 'Lưu thành PDF' : 'In hồ sơ', [el('p', { textContent: `Hồ sơ có tờ khai và ${tat.length - 1} phụ lục.` })],
    [el('button', { textContent: 'Chỉ phần đang xem', onclick: () => { $('#hop').close(); lam([d.p]); } }),
     el('button', { className: 'chinh', textContent: 'Toàn bộ hồ sơ', onclick: () => { $('#hop').close(); lam(tat); } })]);
}
function hop(td, nd, nut) {
  const h = $('#hop');
  h.replaceChildren(el('h2', { textContent: td }), ...nd, el('div', { className: 'nut' }, el('button', { textContent: 'Đóng', onclick: () => h.close() }), ...nut));
  if (!h.open) h.showModal();
}
function xemKy() {
  const d = cur(); if (!d) return;
  hop('Chữ ký số trên hồ sơ', d.ky.length ? d.ky.map((s, i) => {
    const dl = el('dl'), r = (a, b) => b && dl.append(el('dt', { textContent: a }), el('dd', { textContent: b }));
    r('Chức vụ', s.chuc); r('Mã số thuế', s.mst); r('Ngày ký', s.ngay); r('Phần được ký', s.pv); r('Nhà cung cấp', s.cap); r('Số hiệu chứng thư', s.so); r('Hiệu lực', s.han);
    return el('div', { className: 'ck' }, el('b', { textContent: s.ten }), el('div', { className: 'tt' + s.tt, textContent: s.msg }), dl,
      ...(s.so ? [el('button', { textContent: 'Lưu chứng thư (.cer)', onclick: () => G({ c: 'cer', id: d.id, i }) })] : []));
  }) : [el('p', { textContent: 'Hồ sơ này không có chữ ký số.' })], []);
}
function xemMau() {
  hop('Mẫu biểu hiển thị', [el('p', { textContent: `Đang dùng bộ mẫu ${mau.ver} (${mau.so} tệp mẫu), ${mau.rieng ? 'do bạn cập nhật' : 'đi kèm ứng dụng'}.` }),
    el('p', { textContent: 'Khi cơ quan thuế ra mẫu mới, cài bản iTaxViewer mới nhất rồi chọn thư mục cài đặt của nó (thư mục có "data" và "certstore"). Ứng dụng chép lại mẫu và danh sách chứng thư để dùng riêng.' })],
    [...(mau.rieng ? [el('button', { textContent: 'Dùng lại mẫu đi kèm', onclick: () => { $('#hop').close(); G({ c: 'maugoc' }); } })] : []),
     el('button', { className: 'chinh', textContent: 'Chọn thư mục iTaxViewer', onclick: () => { $('#hop').close(); G({ c: 'capnhat' }); } })]);
}
let mau = {};
// Xếp hàng để kết quả chữ ký không đến trước khi hồ sơ nạp xong.
let hang = Promise.resolve();
window.itax = m => { hang = hang.then(() => nhan(m)).catch(e => nhac('Lỗi hiển thị: ' + e.message, true)); };
async function nhan(m) {
  if (m.c === 'ban') document.body.classList.toggle('ban', m.v);
  else if (m.c === 'mau') { mau = m; $('#bo').textContent = `Bộ mẫu ${m.ver}, ${m.so} tệp mẫu`; }
  else if (m.c === 'ganday') {
    $('#ganday').replaceChildren(...(m.ds.length ? [el('h2', { textContent: 'Đã mở gần đây' }), ...m.ds.map(p => el('button', { onclick: () => G({ c: 'moduong', ds: [p] }) }, p.split(/[\\/]/).pop(), el('small', { textContent: p })))] : []));
  } else if (m.c === 'tep') {
    const d = await (await fetch('tep/' + m.id)).json();
    if (!css) css = await (await fetch('mau.css')).text();
    d.p = 0; dungTrang(d);
    const k = tep.findIndex(t => t.id === d.id || t.duong === d.duong);
    if (k >= 0) { if (tep[k].id !== d.id) G({ c: 'dong', id: tep[k].id }); tep[k] = d; chon(k); } else { tep.push(d); chon(tep.length - 1); }
  } else if (m.c === 'ky') {
    const d = tep.find(t => t.id === m.id); if (!d) return;
    m.ky.forEach((x, i) => Object.assign(d.ky[i], x)); d.doi = false; capKy(d);
    if (d === cur()) { veKy(d); if ($('#hop').open && $('#hop h2').textContent.startsWith('Chữ ký')) xemKy(); }
  } else if (m.c === 'nhac') nhac(m.t, m.loi, m.mo ? [el('button', { textContent: 'Mở tệp', onclick: () => G({ c: 'motep', p: m.mo }) })] : []);
  else if (m.c === 'keo') $('#khung').classList.toggle('keo', m.v);
  else if (m.c === 'cssmoi') css = '';
}
$('#mo').onclick = $('#mo2').onclick = () => G({ c: 'mo' });
$('#pdf').onclick = () => xuat('pdf'); $('#in').onclick = () => xuat('in');
$('#ky').onclick = xemKy; $('#mau').onclick = xemMau;
const phong = b => { zoom = Math.min(3, Math.max(.3, (cur()?.z || 1) * b)); tyle(); };
$('#to').onclick = () => phong(1.15); $('#nho').onclick = () => phong(1 / 1.15); $('#tl').onclick = () => { zoom = 0; tyle(); };
addEventListener('resize', () => { if (!zoom) tyle(); });
addEventListener('keydown', e => {
  if (!(e.ctrlKey || e.metaKey)) return;
  const f = { o: () => G({ c: 'mo' }), p: () => xuat('in'), s: () => xuat('pdf'), w: () => cur() && dong(dang), '0': () => { zoom = 0; tyle(); }, '=': () => phong(1.15), '+': () => phong(1.15), '-': () => phong(1 / 1.15) }[e.key.toLowerCase()];
  if (f) { e.preventDefault(); f(); }
});
addEventListener('contextmenu', e => { if (!getSelection().toString()) e.preventDefault(); });
addEventListener('click', e => { const a = e.composedPath().find(x => x.tagName === 'A'); if (a) e.preventDefault(); });
addEventListener('dragover', e => e.preventDefault()); addEventListener('drop', e => e.preventDefault());
G({ c: 'sansang' });
