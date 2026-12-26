// Volley play runtime, prototype 1: lexer, parser, unit checker, bytecode compiler, VM, tick scheduler, reload.
const Volley = (() => {
  const f32 = Math.fround;
  class VolleyError extends Error { constructor(msg, at) { super(msg); this.line = at?.line; this.col = at?.col; } }
  const fail = (msg, at) => { throw new VolleyError(msg, at); };

  /* ---------- types: a quantity is [length, time, degrees, radians] powers, scalar or vector ---------- */
  const Q = (l, t, d = 0, r = 0, vec = false) => ({ k: 'q', d: [l, t, d, r], vec });
  const T = { bool: { k: 'bool' }, text: { k: 'text' }, none: { k: 'void' }, action: { k: 'action' }, result: { k: 'result' }, tween: { k: 'tween' }, sleep: { k: 'sleep' } };
  const NAMED = { __proto__: null,
    f32: Q(0, 0), Seconds: Q(0, 1), Distance: Q(1, 0), Speed: Q(1, -1), Acceleration: Q(1, -2), Degrees: Q(0, 0, 1), Radians: Q(0, 0, 0, 1),
    Vec3: Q(0, 0, 0, 0, true), Displacement3: Q(1, 0, 0, 0, true), Velocity3: Q(1, -1, 0, 0, true), Acceleration3: Q(1, -2, 0, 0, true), bool: T.bool,
  };
  const UNITS = { s: [NAMED.Seconds, 1], ms: [NAMED.Seconds, .001], m: [NAMED.Distance, 1], mps: [NAMED.Speed, 1], mps2: [NAMED.Acceleration, 1], deg: [NAMED.Degrees, 1], rad: [NAMED.Radians, 1] };
  const same = (a, b) => a.k === b.k && (a.k === 'q' ? a.vec === b.vec && a.d.every((x, i) => x === b.d[i]) : a.k === 'handle' || a.k === 'opt' ? same(a.of, b.of) : a.k === 'ref' || a.k === 'rec' ? a.name === b.name : true);
  const show = t => {
    if (t.k === 'q') { const n = Object.keys(NAMED).find(n => NAMED[n].k === 'q' && same(NAMED[n], t)); return n || (t.vec ? 'a vector of ' : '') + ['m', 's', 'deg', 'rad'].map((u, i) => t.d[i] ? u + (t.d[i] === 1 ? '' : '^' + t.d[i]) : '').filter(Boolean).join('·'); }
    return { bool: 'bool', text: 'text', void: 'nothing', action: 'a task that has not started', result: 'Result', tween: 'a tween', sleep: 'a sleep' }[t.k] || (t.k === 'handle' ? `Handle<${show(t.of)}>` : t.k === 'opt' ? show(t.of) + '?' : t.name);
  };
  const ref = name => ({ k: 'ref', name }), handle = name => ({ k: 'handle', of: ref(name) }), opt = of => ({ k: 'opt', of });

  /* what the host offers: the "C boundary" of the draft, played here by JavaScript */
  const HOST = { __proto__: null,
    CharacterBody: { on_ground: T.bool }, Input: { move: { k: 'rec', name: 'Stick' }, jump: { k: 'rec', name: 'Button' }, dash: { k: 'rec', name: 'Button' } },
    Stick: { x: NAMED.f32, y: NAMED.f32 }, Button: { pressed: T.bool },
  };
  const EVENTS = { __proto__: null, Update: ['handle', 'Input', 'Seconds'], Move: ['handle', 'Seconds'] };

  /* ---------- lexer ---------- */
  function lex(src) {
    const out = [], re = /([ \t\r]+)|(\/\/[^\n]*)|(\n)|(\d+(?:\.\d+)?)([A-Za-z_]\w*)?|([A-Za-z_]\w*)|"([^"\n]*)"|(->|&&|\|\||[<>=!]=|[-+*\/]=|[-+*\/=<>!(){}:,.?@])/y;
    let line = 1, start = 0, nl = true;
    while (re.lastIndex < src.length) {
      const at = re.lastIndex, m = re.exec(src), pos = { line, col: at - start + 1, at };
      if (!m) fail(`Unexpected character ${JSON.stringify(src[at])}`, pos);
      if (m[3]) { line++; start = re.lastIndex; nl = true; continue; }
      if (m[1] || m[2]) continue;
      const tok = m[4] ? { t: 'num', v: +m[4], unit: m[5] } : m[6] ? { t: 'id', v: m[6] } : m[7] !== undefined ? { t: 'str', v: m[7] } : { t: m[8], v: m[8] };
      out.push(Object.assign(tok, pos, { nl, end: re.lastIndex })); nl = false;
    }
    out.push({ t: 'end', v: 'the end of the file', line, col: 1, nl: true }); return out;
  }

  /* ---------- parser ---------- */
  function parse(src) {
    const toks = lex(src); let i = 0, depth = 0, nested = 0;
    const peek = v => toks[i].v === v && toks[i].t !== 'str', next = () => toks[i + 1 < toks.length ? i++ : i], eat = v => peek(v) ? next() : null;
    const need = v => eat(v) || fail(`Expected "${v}" but found "${toks[i].v}"`, toks[i]);
    const name = what => toks[i].t === 'id' ? next() : fail(`Expected ${what} but found "${toks[i].v}"`, toks[i]);
    const nest = f => { if (nested >= 60) fail('This is nested too deeply', toks[i]); nested++; const r = f(); nested--; return r; };
    const type = () => nest(() => { const n = name('a type'); let t = { n: n.v, line: n.line, col: n.col }; if (eat('<')) { t.arg = type(); need('>'); } return t; });
    const block = () => nest(() => { need('{'); const d = depth; depth = 0; const b = []; while (!peek('}')) { if (toks[i].t === 'end') fail('A "{" is never closed', toks[i]); b.push(stmt()); } next(); depth = d; return b; });
    const args = () => { need('('); depth++; const a = []; while (!peek(')')) { a.push(expr()); if (!eat(',')) break; } depth--; need(')'); return a; };
    const LEVELS = [['||'], ['&&'], ['==', '!=', '<', '<=', '>', '>='], ['+', '-'], ['*', '/']];
    const expr = () => nest(() => level(0));
    function level(l) {
      if (l === LEVELS.length) return unary();
      let a = level(l + 1);
      while (LEVELS[l].includes(toks[i].t) && (depth || !toks[i].nl)) { const o = next(); a = { e: 'bin', op: o.t, a, b: level(l + 1), line: o.line, col: o.col }; }
      return a;
    }
    function unary() { const o = eat('-') || eat('!'); return o ? { e: 'un', op: o.t, a: nest(unary), line: o.line, col: o.col } : postfix(); }
    function postfix() {
      const k = next(), at = { line: k.line, col: k.col }; let a;
      if (k.t === 'num') a = { e: 'num', v: k.v, unit: k.unit, ...at };
      else if (k.t === 'str') a = { e: 'str', v: k.v, ...at };
      else if (k.t === '(') { depth++; a = expr(); depth--; need(')'); }
      else if (k.v === 'if' && k.t === 'id') { const c = expr(); need('{'); const x = expr(); need('}'); need('else'); let y; if (peek('if')) y = nest(postfix); else { need('{'); y = expr(); need('}'); } return { e: 'if', c, x, y, ...at }; }
      else if (k.t === 'id') a = { e: 'name', v: k.v, ...at };
      else fail(`Expected a value but found "${k.v}"`, k);
      for (let links = 1; ; links++) {
        if (links > 60) fail('This is nested too deeply', toks[i]);
        if (peek('(') && !toks[i].nl) a = { e: 'call', f: a, args: args(), line: a.line, col: a.col };
        else if (eat('.')) { const n = name('a field name'); a = { e: 'dot', a, n: n.v, line: n.line, col: n.col }; }
        else return a;
      }
    }
    const stmt = () => nest(stmtInner);
    function stmtInner() {
      const k = toks[i], at = { line: k.line, col: k.col };
      if (eat('let') || eat('var')) { const n = name('a name'), ty = eat(':') && type(); need('='); const v = expr(), other = eat('else') && block(); return { s: 'let', mut: k.v === 'var', n: n.v, ty, v, other, ...at }; }
      if (eat('if')) { const c = expr(), a = block(); let b = null; if (eat('else')) b = peek('if') ? [stmt()] : block(); return { s: 'if', c, a, b, ...at }; }
      if (eat('for')) { need('await'); const n = name('a name'); need('in'); return { s: 'for', n: n.v, v: expr(), body: block(), ...at }; }
      if (eat('return')) return { s: 'return', v: peek('}') || toks[i].nl ? null : expr(), ...at };
      if (eat('await')) return { s: 'await', v: expr(), ...at };
      const a = expr(), o = ['=', '+=', '-=', '*=', '/='].includes(toks[i].t) && next();
      return o ? { s: 'set', to: a, op: o.t[0] === '=' ? null : o.t[0], v: expr(), ...at } : { s: 'expr', v: a, ...at };
    }
    need('play'); need('module'); const mod = { name: name('a module name').v, consts: [], structs: { __proto__: null }, fns: { __proto__: null } };
    while (toks[i].t !== 'end') {
      const at = toks[i], tags = {};
      while (eat('@')) { const n = name('an attribute'); tags[n.v] = peek('(') ? (next(), [next().v, need(')')][0]) : true; if (!['tuning', 'on'].includes(n.v)) fail(`Unknown attribute @${n.v}`, n); }
      if (eat('const')) { const n = name('a name'); need('='); mod.consts.push({ n: n.v, v: expr(), line: n.line, col: n.col }); continue; }
      if (eat('struct')) {
        const n = name('a name'), fields = []; need('{');
        while (!peek('}')) {
          let from; if (eat('@')) { const a = name('an attribute'); if (a.v !== 'renamed_from') fail(`Unknown field attribute @${a.v}`, a); need('('); from = next().v; need(')'); }
          const f = name('a field name'); need(':'); const ty = type(), def = eat('=') ? expr() : null; eat(','); fields.push({ n: f.v, ty, def, from, line: f.line, col: f.col });
        }
        next(); if (mod.structs[n.v]) fail(`${n.v} is defined twice`, n); mod.structs[n.v] = { name: n.v, tuning: !!tags.tuning, fields, line: n.line, col: n.col }; continue;
      }
      const isAsync = !!eat('async');
      if (eat('fn')) {
        const n = name('a function name'), params = []; need('(');
        while (!peek(')')) { const p = name('a parameter name'); need(':'); params.push({ n: p.v, ty: type(), line: p.line, col: p.col }); if (!eat(',')) break; } need(')');
        const ret = eat('->') ? type() : null; if (mod.fns[n.v]) fail(`${n.v} is defined twice`, n);
        mod.fns[n.v] = { name: n.v, async: isAsync, on: tags.on, params, ret, body: block(), line: n.line, col: n.col }; continue;
      }
      fail(`Expected const, struct or fn but found "${at.v}"`, toks[i]);
    }
    return mod;
  }

  /* ---------- checker and bytecode compiler, one pass ---------- */
  const OPS = ['CONST', 'LOAD', 'STORE', 'POP', 'DUP', 'GETF', 'SETF', 'GETT', 'COMP', 'SETCOMP', 'ADD', 'SUB', 'MUL', 'DIV', 'VADD', 'VSUB', 'VMUL', 'MULV', 'VDIV', 'NEG', 'VNEG', 'NOT', 'LT', 'LE', 'GT', 'GE', 'EQ', 'NE', 'JMP', 'JF', 'JT', 'JNONE', 'CALL', 'ACTION', 'HOST', 'RET', 'TWEEN', 'NEXT', 'SLEEP'];
  const O = Object.fromEntries(OPS.map((n, i) => [n, i]));
  const f = NAMED.f32, v3 = NAMED.Vec3;
  const FUNCS = {
    ease_out_quad: [[f], f, (_, t) => f32(t * f32(2 - t))], ease_in_quad: [[f], f, (_, t) => f32(t * t)],
    Vec3: [[f, f, f], v3, (_, x, y, z) => [x, y, z]], tween: [[NAMED.Seconds], T.tween, (_, d) => d], sleep: [[NAMED.Seconds], T.sleep, (_, d) => d],
  };
  const METHODS = {
    is_zero: [t => t.k === 'q' && t.vec, [], T.bool, (_, v) => v.every(x => x === 0)],
    normalized: [t => t.k === 'q' && t.vec, [], v3, (_, v) => { const n = Math.sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]); return v.map(x => n ? f32(x / n) : 0); }],
    get: [t => t.k === 'handle', [], null, (w, h) => w.lookup(h)],
    spawn: [t => t.k === 'handle', [T.action], T.result, (w, h, a) => w.start(h, null, a)],
    replace: [t => t.k === 'handle', [T.text, T.action], T.result, (w, h, key, a) => w.start(h, key, a)],
    is_err: [t => t.k === 'result', [], T.bool, (_, r) => !r.ok],
    move: [t => t.k === 'ref' && t.name === 'CharacterBody', [NAMED.Displacement3], T.none, (w, b, d) => { w.host.move(b, d); return null; }, true],
  };
  const HOSTFN = [], hostId = fn => { const i = HOSTFN.indexOf(fn); return i < 0 ? HOSTFN.push(fn) - 1 : i; };

  function compile(src) {
    const mod = parse(src), consts = {}, prog = { name: mod.name, src, fns: {}, structs: {}, handlers: { Update: [], Move: [] } };
    const typeOf = t => {
      if (t.n === 'Handle') { if (!t.arg) fail('Handle needs a type, as in Handle<Player>', t); if (!mod.structs[t.arg.n] && t.arg.n !== 'CharacterBody') fail(`There is no type called ${t.arg.n}`, t.arg); return handle(t.arg.n); }
      if (NAMED[t.n]) return NAMED[t.n]; if (mod.structs[t.n]) return ref(t.n); if (HOST[t.n]) return { k: 'rec', name: t.n };
      fail(`There is no type called ${t.n}`, t);
    };
    const fieldsOf = { __proto__: null };
    for (const s of Object.values(mod.structs)) { const m = fieldsOf[s.name] = { __proto__: null }; for (const x of s.fields) { if (m[x.n]) fail(`${s.name}.${x.n} is defined twice`, x); m[x.n] = typeOf(x.ty); } }

    function unit(fn) { // compiles one function (or one constant expression) to bytecode
      const code = [], pool = [], lines = [], uses = new Set(), calls = new Set(); let scopes = [{}], slots = 0, epoch = 0, epochs = 0;
      const emit = (op, a = 0, at) => { code.push(O[op], a); lines.push(at?.line ?? lines.at(-1) ?? 0); return code.length - 1; };
      const k = v => { pool.push(v); return pool.length - 1; }, patch = p => { code[p] = code.length; };
      const find = n => { for (let i = scopes.length; i--;) if (Object.hasOwn(scopes[i], n)) return scopes[i][n]; };
      const declare = (n, t, mut, at) => { if (Object.hasOwn(scopes.at(-1), n)) fail(`${n} is already defined here`, at); return scopes.at(-1)[n] = { t, mut, slot: slots++, epoch }; };
      const want = (t, w, at, what = 'This') => { if (same(t, w)) return; if (t.k === 'opt') fail(`${what} may be missing. Unwrap it first with "else { return }"`, at); fail(`${what} needs ${show(w)}, but this is ${show(t)}`, at); };
      const numeric = (t, at) => { if (t.k === 'opt') fail('This may be missing. Unwrap it first with "else { return }"', at); if (t.k !== 'q') fail(`Expected a number or quantity, but this is ${show(t)}`, at); };

      function arith(op, a, b, at) {
        numeric(a, at); numeric(b, at);
        if (op === '+' || op === '-') { if (!same(a, b)) fail(`Cannot ${op === '+' ? 'add' : 'subtract'} ${show(b)} ${op === '+' ? 'to' : 'from'} ${show(a)}`, at); emit((a.vec ? 'V' : '') + (op === '+' ? 'ADD' : 'SUB'), 0, at); return a; }
        if (b.vec && (op === '/' || a.vec)) fail(`Cannot ${op === '/' ? 'divide by a vector' : 'multiply two vectors'}`, at);
        emit(op === '*' ? a.vec ? 'VMUL' : b.vec ? 'MULV' : 'MUL' : a.vec ? 'VDIV' : 'DIV', 0, at);
        return { k: 'q', d: a.d.map((x, i) => op === '*' ? x + b.d[i] : x - b.d[i]), vec: a.vec || b.vec };
      }
      function field(t, n, at) {
        if (t.k === 'opt') fail('This object may be missing. Unwrap it first with "else { return }"', at);
        if (t.k === 'handle') fail(`Use .get() to reach the ${show(t.of)} behind this handle`, at);
        if (t.k === 'q' && t.vec && 'xyz'.includes(n) && n.length === 1) { emit('COMP', 'xyz'.indexOf(n), at); return { ...t, vec: false }; }
        if (t.k === 'rec' || t.k === 'ref' && HOST[t.name]) { const h = HOST[t.name][n] || fail(`${t.name} has no field called ${n}`, at); emit('GETF', k(n), at); return h; }
        if (t.k !== 'ref') fail(`${show(t)} has no field called ${n}`, at);
        const x = fieldsOf[t.name][n] || fail(`${t.name} has no field called ${n}`, at);
        uses.add(t.name + '.' + n); emit(mod.structs[t.name].tuning ? 'GETT' : 'GETF', k(n), at); return x;
      }
      function call(args, want_, at, label) { if (args.length !== want_.length) fail(`${label} takes ${want_.length} value${want_.length === 1 ? '' : 's'}, not ${args.length}`, at); args.forEach((a, i) => want(expr(a), want_[i], a, label)); }
      const mutable = a => a.e === 'name' ? find(a.v)?.mut : a.e === 'dot' ? mutable(a.a) : false;

      function expr(x) {
        switch (x.e) {
          case 'num': { if (!x.unit) { emit('CONST', k(f32(x.v)), x); return f; } const u = Object.hasOwn(UNITS, x.unit) ? UNITS[x.unit] : fail(`Unknown unit "${x.unit}". Try ${Object.keys(UNITS).join(', ')}`, x); emit('CONST', k(f32(x.v * u[1])), x); return u[0]; }
          case 'str': emit('CONST', k(x.v), x); return T.text;
          case 'name': {
            if (x.v === 'true' || x.v === 'false') { emit('CONST', k(x.v === 'true'), x); return T.bool; }
            const l = find(x.v);
            if (l) { if (l.t.k === 'ref' && l.epoch !== epoch) fail(`${x.v} came from .get() before an await, so it may be gone. Call .get() again`, x); emit('LOAD', l.slot, x); return l.t; }
            if (Object.hasOwn(consts, x.v)) { emit('CONST', k(consts[x.v].v), x); return consts[x.v].t; }
            return fail(`${x.v} is not defined`, x);
          }
          case 'dot': if (x.a.e === 'name' && x.n === 'zero' && NAMED[x.a.v]?.vec) { emit('CONST', k([0, 0, 0]), x); return NAMED[x.a.v]; } return field(expr(x.a), x.n, x);
          case 'un': { const t = expr(x.a); if (x.op === '!') { want(t, T.bool, x, '"!"'); emit('NOT', 0, x); return t; } numeric(t, x); emit(t.vec ? 'VNEG' : 'NEG', 0, x); return t; }
          case 'if': { want(expr(x.c), T.bool, x.c, '"if"'); const a = emit('JF', 0, x), t = expr(x.x), b = emit('JMP'); patch(a); want(expr(x.y), t, x.y, 'The "else" value'); patch(b); return t; }
          case 'bin': {
            if (x.op === '&&' || x.op === '||') { want(expr(x.a), T.bool, x.a, `"${x.op}"`); emit('DUP'); const j = emit(x.op === '&&' ? 'JF' : 'JT', 0, x); emit('POP'); want(expr(x.b), T.bool, x.b, `"${x.op}"`); patch(j); return T.bool; }
            const a = expr(x.a), b = expr(x.b); if ('+-*/'.includes(x.op)) return arith(x.op, a, b, x);
            if (!same(a, b)) fail(`Cannot compare ${show(a)} with ${show(b)}`, x); if (x.op.length === 1 || '<>'.includes(x.op[0])) { numeric(a, x); if (a.vec) fail('Vectors have no order', x); } else if (!['q', 'bool', 'text'].includes(a.k)) fail(`Cannot compare ${show(a)}`, x);
            emit({ '<': 'LT', '<=': 'LE', '>': 'GT', '>=': 'GE', '==': 'EQ', '!=': 'NE' }[x.op], 0, x); return T.bool;
          }
          case 'call': {
            if (x.f.e === 'name') {
              const n = x.f.v, g = Object.hasOwn(mod.fns, n) && mod.fns[n];
              if (g) { if (fn.constant) fail('Only built-in functions can be used here', x); if (g.on) fail(`${n} runs on an event and cannot be called directly`, x); call(x.args, g.params.map(p => typeOf(p.ty)), x, n); calls.add(n); emit(g.async ? 'ACTION' : 'CALL', k([n, x.args.length]), x); return g.async ? T.action : g.ret ? typeOf(g.ret) : T.none; }
              if (['lerp', 'min', 'max'].includes(n)) {
                const a = x.args.length === (n === 'lerp' ? 3 : 2) ? expr(x.args[0]) : fail(`${n} takes ${n === 'lerp' ? 3 : 2} values`, x); numeric(a, x); want(expr(x.args[1]), a, x.args[1], n); if (n === 'lerp') want(expr(x.args[2]), f, x.args[2], n); else if (a.vec) fail(`${n} works on single values`, x);
                emit('HOST', k([hostId(n === 'lerp' ? LERP : n === 'min' ? MIN : MAX), x.args.length]), x); return a;
              }
              const h = Object.hasOwn(FUNCS, n) ? FUNCS[n] : fail(`There is no function called ${n}`, x); if ((n === 'tween' || n === 'sleep') && !fn.async) fail(`${n} only works inside an async fn`, x);
              call(x.args, h[0], x, n); emit('HOST', k([hostId(h[2]), x.args.length]), x); return h[1];
            }
            if (x.f.e !== 'dot') fail('This cannot be called', x);
            if (x.f.a.e === 'name' && x.f.a.v === 'log' && !find('log')) { if (x.f.n !== 'warn') fail(`log has no function called ${x.f.n}`, x); call(x.args, [T.text], x, 'log.warn'); emit('HOST', k([hostId(WARN), 1]), x); return T.none; }
            const t = expr(x.f.a), m = Object.hasOwn(METHODS, x.f.n) && METHODS[x.f.n]; if (t.k === 'opt') fail('This may be missing. Unwrap it first with "else { return }"', x.f); if (!m || !m[0](t)) fail(`${show(t)} has no function called ${x.f.n}`, x.f);
            if (m[4] && !mutable(x.f.a)) fail(`${x.f.n} changes this object, so declare it with "var"`, x.f);
            call(x.args, m[1], x.f, x.f.n); emit('HOST', k([hostId(m[3]), x.args.length + 1]), x.f); return m[2] || opt(t.of);
          }
        }
      }
      const scoped = b => { scopes.push({}); b.forEach(stmt); scopes.pop(); };
      const awaited = () => { epoch = ++epochs; };
      function stmt(x) {
        if (x.s === 'let') {
          let t = expr(x.v); if (t.k === 'void') fail('This does not return a value', x);
          if (x.other) { if (t.k !== 'opt') fail(`This is always present, so "else" is not needed`, x); const j = emit('JNONE', 0, x), go = emit('JMP'); patch(j); scoped(x.other); if (x.other.at(-1)?.s !== 'return') fail('This "else" must end with return', x); patch(go); t = t.of; }
          if (x.ty) want(t, typeOf(x.ty), x, x.n); emit('STORE', declare(x.n, t, x.mut, x).slot, x);
        } else if (x.s === 'set') set(x);
        else if (x.s === 'if') { want(expr(x.c), T.bool, x.c, '"if"'); const j = emit('JF', 0, x), e0 = epoch; scoped(x.a); const e1 = epoch; if (x.b) { const o = emit('JMP'); patch(j); epoch = e0; scoped(x.b); patch(o); } else { patch(j); if (e1 !== e0) epoch = e0; } if (e1 !== e0 || epoch !== e0) awaited(); }
        else if (x.s === 'for') {
          if (!fn.async) fail('"for await" only works inside an async fn', x); const t = expr(x.v); if (t.k !== 'tween') fail(`"for await" needs a tween, but this is ${show(t)}`, x.v);
          emit('TWEEN', 0, x); const it = slots++; emit('STORE', it, x); const top = code.length; awaited(); emit('LOAD', it, x); const j = emit('NEXT', 0, x);
          scopes.push({}); emit('STORE', declare(x.n, f, false, x).slot, x); x.body.forEach(stmt); scopes.pop(); emit('JMP', top, x); patch(j); awaited();
        } else if (x.s === 'await') { if (!fn.async) fail('"await" only works inside an async fn', x); const t = expr(x.v); if (t.k !== 'sleep') fail(`This prototype can only await sleep(...), not ${show(t)}`, x.v); emit('SLEEP', 0, x); awaited(); }
        else if (x.s === 'return') { if (x.v) { if (!fn.ret) fail(`${fn.name} does not return a value`, x); want(expr(x.v), typeOf(fn.ret), x.v, 'return'); } else { if (fn.ret) fail(`${fn.name} must return ${show(typeOf(fn.ret))}`, x); emit('CONST', k(null), x); } emit('RET', 0, x); }
        else { const t = expr(x.v); if (t.k === 'result') fail('This can fail. Check it with .is_err()', x.v); if (t.k === 'action') fail('This creates a task but never starts it. Pass it to spawn or replace', x.v); if (t.k !== 'void') fail('This value is never used', x.v); emit('POP', 0, x); }
      }
      function set(x) {
        const to = x.to;
        const run = cur => { if (x.op) want(arith(x.op, cur, expr(x.v), x), cur, x, 'This'); else want(expr(x.v), cur, x.v, 'This'); };
        if (to.e === 'name') { const l = find(to.v) || fail(`${to.v} is not defined`, to); if (!l.mut) fail(`${to.v} was made with "let". Use "var" if it should change`, to); if (x.op) emit('LOAD', l.slot, x); run(l.t); emit('STORE', l.slot, x); return; }
        if (to.e !== 'dot') fail('This cannot be assigned to', to);
        if (!mutable(to)) fail('This is read-only here. Declare the object with "var" to change it', to);
        const own = t => { if (t.k === 'ref' && mod.structs[t.name]?.tuning) fail('Tuning values are read-only in gameplay code. Change the default or set an override', to); if (t.k === 'opt') fail('This object may be missing. Unwrap it first with "else { return }"', to); return t; };
        // object.field.x = value keeps the object under the vector, so the new vector can be stored back
        if (to.a.e === 'dot') {
          const o = own(expr(to.a.a)); if (o.k === 'ref' && mod.structs[o.name] && fieldsOf[o.name][to.a.n]?.vec) { emit('DUP', 0, x); const v = field(o, to.a.n, to.a); ['x', 'y', 'z'].includes(to.n) || fail(`${show(v)} has no part called ${to.n}`, to); const c = { ...v, vec: false }, i = 'xyz'.indexOf(to.n); if (x.op) { emit('DUP', 0, x); emit('COMP', i, x); } run(c); emit('SETCOMP', i, x); emit('SETF', k(to.a.n), x); return; }
          own(field(o, to.a.n, to.a)); fail('This cannot be assigned to', to);
        }
        const o = own(expr(to.a)); if (o.k !== 'ref' || !mod.structs[o.name]) fail(`${show(o)} cannot be changed here`, to);
        const t = fieldsOf[o.name][to.n] || fail(`${o.name} has no field called ${to.n}`, to); if (t.k === 'ref') fail('Tuning values are read-only in gameplay code. Change the default or set an override', to); uses.add(o.name + '.' + to.n); if (x.op) { emit('DUP', 0, x); emit('GETF', k(to.n), x); } run(t); emit('SETF', k(to.n), x);
      }
      return { code, pool, lines, uses, calls, expr, stmt, emit, k, declare, slots: () => slots };
    }
    const constant = (x, what) => { const u = unit({ name: what, constant: true }); const t = u.expr(x); if (t.k !== 'q' && t.k !== 'bool') fail(`${what} must be a plain value`, x); u.emit('RET', 0, x); return { t, v: exec({ code: u.code, pool: u.pool, lines: u.lines, ip: 0, stack: [], slots: [] }, null, { left: 1000 }) }; };
    for (const c of mod.consts) { if (consts[c.n]) fail(`${c.n} is defined twice`, c); consts[c.n] = constant(c.v, c.n); }
    for (const s of Object.values(mod.structs)) {
      const out = prog.structs[s.name] = { name: s.name, tuning: s.tuning, fields: {} };
      for (const x of s.fields) {
        const t = fieldsOf[s.name][x.n]; if (t.k === 'ref' && !mod.structs[t.name].tuning) fail(`Store a Handle<${t.name}>, not the object itself`, x);
        let v; if (x.def) { const c = constant(x.def, x.n); if (!same(c.t, t)) fail(`${x.n} needs ${show(t)}, but this is ${show(c.t)}`, x.def); v = c.v; } else if (s.tuning) fail(`${x.n} needs a default value`, x);
        out.fields[x.n] = { t, v, from: x.from, has: !!x.def, line: x.line, col: x.col };
      }
    }
    for (const g of Object.values(mod.fns)) {
      const pt = g.params.map(p => typeOf(p.ty));
      if (g.on) { const e = EVENTS[g.on] || fail(`The host has no event called ${g.on}. It offers ${Object.keys(EVENTS).join(' and ')}`, g); if (g.async) fail('An event handler cannot be async', g); if (pt.length !== e.length || pt.some((t, i) => e[i] === 'handle' ? t.k !== 'handle' || !mod.structs[t.of.name] : show(t) !== e[i])) fail(`${g.on} handlers take (${e.map(n => n === 'handle' ? 'Handle<...>' : n).join(', ')})`, g); }
      if (g.async) pt.forEach((t, i) => { if (t.k === 'ref') fail(`An async fn cannot hold ${show(t)} across an await. Pass a Handle<${t.name}>`, g.params[i]); });
      const u = unit(g); g.params.forEach((p, i) => u.declare(p.n, pt[i], false, p)); g.body.forEach(u.stmt);
      if (g.ret && g.body.at(-1)?.s !== 'return') fail(`${g.name} must end with return`, g);
      u.emit('CONST', u.k(null)); u.emit('RET');
      prog.fns[g.name] = { name: g.name, async: g.async, code: Int32Array.from(u.code), pool: u.pool, lines: u.lines, uses: u.uses, calls: u.calls, line: g.line, prog };
      if (g.on) prog.handlers[g.on].push({ fn: g.name, type: pt[0].of.name });
    }
    // everything a function can touch, including through the helpers it calls
    for (const g of Object.values(prog.fns)) { const seen = new Set(), all = new Set(), walk = n => { if (seen.has(n)) return; seen.add(n); prog.fns[n].uses.forEach(x => all.add(x)); prog.fns[n].calls.forEach(walk); }; walk(g.name); g.deps = all; }
    return prog;
  }

  /* ---------- virtual machine ---------- */
  const LERP = (_, a, b, t) => Array.isArray(a) ? a.map((x, i) => f32(x + f32(f32(b[i] - x) * t))) : f32(a + f32(f32(b - a) * t));
  const MIN = (_, a, b) => Math.min(a, b), MAX = (_, a, b) => Math.max(a, b), WARN = (w, m) => { w.note('warn', m); return null; };
  const SUSPEND = Symbol('suspend'), ENDED = Symbol('ended'); // ended: its own code replaced the running task, so not one more line of it may run
  function exec(fr, w, budget, depth = 0) {
    const { code, pool } = fr, s = fr.stack, L = fr.slots; let ip = fr.ip;
    const fault = m => { const e = new VolleyError(m, { line: fr.lines[Math.max(0, (ip - 2) >> 1)] }); e.fault = true; throw e; };
    if (depth > 64) fault('Too many nested calls');
    for (;;) {
      if (--budget.left < 0) fault('This ran too long and was stopped');
      const op = code[ip], a = code[ip + 1]; ip += 2; let x, y;
      switch (op) {
        case O.CONST: s.push(pool[a]); break;
        case O.LOAD: s.push(L[a]); break;
        case O.STORE: L[a] = s.pop(); break;
        case O.POP: s.pop(); break;
        case O.DUP: s.push(s[s.length - 1]); break;
        case O.GETF: s.push(s.pop().f[pool[a]]); break;
        case O.SETF: y = s.pop(); s.pop().f[pool[a]] = y; break;
        case O.GETT: s.push(w.tuned(s.pop(), pool[a])); break;
        case O.COMP: s.push(s.pop()[a]); break;
        case O.SETCOMP: y = s.pop(); x = s.pop().slice(); x[a] = y; s.push(x); break;
        case O.ADD: y = s.pop(); s.push(f32(s.pop() + y)); break;
        case O.SUB: y = s.pop(); s.push(f32(s.pop() - y)); break;
        case O.MUL: y = s.pop(); s.push(f32(s.pop() * y)); break;
        case O.DIV: y = s.pop(); s.push(f32(s.pop() / y)); break;
        case O.VADD: y = s.pop(); x = s.pop(); s.push([f32(x[0] + y[0]), f32(x[1] + y[1]), f32(x[2] + y[2])]); break;
        case O.VSUB: y = s.pop(); x = s.pop(); s.push([f32(x[0] - y[0]), f32(x[1] - y[1]), f32(x[2] - y[2])]); break;
        case O.MULV: y = s.pop(); x = s.pop(); s.push(y.map(v => f32(v * x))); break;
        case O.VMUL: y = s.pop(); x = s.pop(); s.push(x.map(v => f32(v * y))); break;
        case O.VDIV: y = s.pop(); x = s.pop(); s.push(x.map(v => f32(v / y))); break;
        case O.NEG: s.push(-s.pop()); break;
        case O.VNEG: s.push(s.pop().map(v => -v)); break;
        case O.NOT: s.push(!s.pop()); break;
        case O.LT: y = s.pop(); s.push(s.pop() < y); break;
        case O.LE: y = s.pop(); s.push(s.pop() <= y); break;
        case O.GT: y = s.pop(); s.push(s.pop() > y); break;
        case O.GE: y = s.pop(); s.push(s.pop() >= y); break;
        case O.EQ: case O.NE: y = s.pop(); x = s.pop(); x = Array.isArray(x) ? x.every((v, i) => v === y[i]) : x === y; s.push(op === O.EQ ? x : !x); break;
        case O.JMP: ip = a; break;
        case O.JF: if (!s.pop()) ip = a; break;
        case O.JT: if (s.pop()) ip = a; break;
        case O.JNONE: if (s[s.length - 1] === null) { s.pop(); ip = a; } break;
        case O.CALL: { const [n, c] = pool[a]; const r = exec(frame(fr.fn.prog.fns[n], s.splice(s.length - c, c)), w, budget, depth + 1); if (r === ENDED) return ENDED; s.push(r); break; }
        case O.ACTION: { const [n, c] = pool[a]; s.push({ fn: fr.fn.prog.fns[n], args: s.splice(s.length - c, c) }); break; }
        case O.HOST: { const [n, c] = pool[a]; s.push(HOSTFN[n](w, ...s.splice(s.length - c, c))); if (w?.running?.dead) return ENDED; break; }
        case O.RET: return s.pop();
        case O.TWEEN: { const d = s.pop(); if (!(d < 1e6)) fault('This duration is too long'); s.push({ k: 0, d, n: w.ticks(d) }); break; }
        case O.NEXT: { // at most one tween step per task per tick, and an exact 1 on the last
          const it = s[s.length - 1], task = fr.task;
          if (it.k === it.n) { s.pop(); ip = a; break; }
          if (task.stepped === w.tickNo) { task.wake = w.tickNo + 1; fr.ip = ip - 2; return SUSPEND; }
          s.pop(); it.k++; task.stepped = w.tickNo; s.push(it.k === it.n ? 1 : f32(f32(it.k * w.dt) / it.d)); break;
        }
        case O.SLEEP: { const d = s.pop(); if (!(d < 1e6)) fault('This duration is too long'); fr.task.wake = w.tickNo + w.ticks(d); fr.ip = ip; return SUSPEND; }
      }
    }
  }
  const frame = (fn, args) => ({ fn, code: fn.code, pool: fn.pool, lines: fn.lines, ip: 0, stack: [], slots: args });

  /* ---------- world: slots, fixed ticks, tasks, reload ---------- */
  class World {
    constructor(src, { hz = 60, maxTasks = 32, host } = {}) {
      Object.assign(this, { hz, dt: f32(1 / hz), maxTasks, tickNo: 0, slots: [], tasks: [], log: [], faults: [], running: null, nextTask: 1, defaults: {} });
      this.host = host || { move: (b, d) => { const p = b.pos; for (let i = 0; i < 3; i++) p[i] = f32(p[i] + d[i]); b.f.on_ground = p[1] <= 0; if (p[1] < 0) p[1] = 0; } };
      this.install(compile(src));
    }
    note(kind, text) { if (kind === 'fault' && this.keepsHappening(text)) return; this.log.push({ tick: this.tickNo, kind, text }); if (this.log.length > 200) this.log.shift(); }
    // a fault in every tick is one message, until it has stayed away for a second or new code goes in
    keepsHappening(text) { this.faults = this.faults.filter(f => this.tickNo - f.last <= this.hz); const f = this.faults.find(f => f.text === text); if (f) f.last = this.tickNo; else this.faults.push({ text, last: this.tickNo }); return !!f; }
    // ticks a duration lasts, as a whole number, so rounding can never add an extra step
    ticks(d) { return Math.max(1, Math.ceil(d * this.hz - 1e-3)); }
    install(p) { this.prog = p; this.defaults = {}; for (const s of Object.values(p.structs)) if (s.tuning) this.defaults[s.name] = Object.fromEntries(Object.entries(s.fields).map(([n, x]) => [n, x.v])); }
    add(obj) { let slot = this.slots.findIndex(s => !s.obj && !s.busy); if (slot < 0) slot = this.slots.push({ gen: 0 }) - 1; const s = this.slots[slot]; s.gen++; s.obj = obj; return { slot, gen: s.gen, type: obj.type }; }
    lookup(h) { const s = this.slots[h.slot]; return s && s.gen === h.gen && s.obj || null; }
    tuned(rec, n) { return Object.hasOwn(rec.over, n) ? rec.over[n] : this.defaults[rec.type][n]; }
    spawn(type, name, pos = [0, 0, 0]) {
      const body = this.add({ type: 'CharacterBody', pos: pos.slice(), f: { on_ground: true } }), s = this.prog.structs[type], o = { type, name, f: {} };
      for (const [n, x] of Object.entries(s.fields)) o.f[n] = this.initial(x, body); return this.add(o);
    }
    initial(x, body) { return x.t.k === 'handle' ? x.t.of.name === 'CharacterBody' ? body : null : x.t.k === 'ref' ? { type: x.t.name, over: {} } : x.has ? x.v : x.t.k === 'bool' ? false : x.t.vec ? [0, 0, 0] : 0; }
    destroy(h) { const o = this.lookup(h); if (!o) return; this.slots[h.slot].obj = null; this.tasks = this.tasks.filter(t => { const mine = t.owner.slot === h.slot && t.owner.gen === h.gen; if (mine) t.dead = true; return !mine; }); const b = o.f.body; if (b && this.lookup(b)) this.slots[b.slot].obj = null; }
    start(owner, key, action) {
      const old = key !== null && this.tasks.find(t => t.key === key && t.owner.slot === owner.slot && t.owner.gen === owner.gen);
      if (!this.lookup(owner) || this.tasks.length - (old ? 1 : 0) >= this.maxTasks) return { ok: false };
      if (old) { old.dead = true; this.tasks.splice(this.tasks.indexOf(old), 1); }
      const t = { id: this.nextTask++, key, owner, fn: action.fn, wake: this.inTasks ? this.tickNo + 1 : this.tickNo, stepped: -1 }; t.frame = frame(action.fn, action.args.slice()); t.frame.task = t; this.tasks.push(t); return { ok: true };
    }
    guard(label, run) { try { return run(); } catch (e) { if (!e.fault) throw e; this.note('fault', `${label} stopped at line ${e.line}: ${e.message}`); return null; } }
    each(event, args) {
      for (const h of this.prog.handlers[event]) for (let i = 0; i < this.slots.length; i++) { const s = this.slots[i]; if (s.obj?.type !== h.type) continue; const me = { slot: i, gen: s.gen, type: h.type }; this.guard(h.fn, () => exec(frame(this.prog.fns[h.fn], [me, ...args(s.obj)]), this, { left: 20000 })); }
    }
    tick(input) { // Draft 2, section 02
      this.tickNo++; const pack = o => { const i = typeof input === 'function' ? input(o) : input || {}; return { f: { move: { f: { x: f32(i.x || 0), y: f32(i.y || 0) } }, jump: { f: { pressed: !!i.jump } }, dash: { f: { pressed: !!i.dash } } } }; };
      this.each('Update', o => [pack(o), this.dt]);
      this.inTasks = true;
      for (const t of this.tasks.slice()) if (!t.dead && t.wake <= this.tickNo) { this.running = t; const r = this.guard(t.fn.name, () => exec(t.frame, this, { left: 20000 })); this.running = null; if (r !== SUSPEND) t.dead = true; }
      this.inTasks = false; this.tasks = this.tasks.filter(t => !t.dead);
      this.each('Move', () => [this.dt]);
    }
    // Validate everything first, then swap code, state and tuning together, or change nothing.
    reload(src) {
      let next; try { next = compile(src); } catch (e) { if (!(e instanceof VolleyError)) throw e; return { ok: false, why: 'code', line: e.line, col: e.col, message: e.message }; }
      const old = this.prog, moves = [], refuse = (message, x, extra) => ({ ok: false, why: 'live', message, line: x?.line, col: x?.col, ...extra });
      const holder = dep => this.tasks.find(t => t.fn.deps.has(dep)), live = new Set(this.slots.filter(s => s.obj && s.obj.type !== 'CharacterBody').map(s => s.obj.type));
      for (const s of Object.values(old.structs)) {
        const n = next.structs[s.name]; const used = live.has(s.name) || s.tuning;
        if (!n) { if (live.has(s.name)) return refuse(`${s.name} is still used by objects in the level`); const t = this.tasks.find(t => [...t.fn.deps].some(d => d.startsWith(s.name + '.'))); if (t) return refuse(`${s.name} is still used by ${this.describe(t)}`); continue; }
        if (n.tuning !== s.tuning && used) return refuse(`${s.name} cannot switch between tuning and state while the game runs`);
        const renamed = {}; for (const [k, x] of Object.entries(n.fields)) if (x.from && s.fields[x.from] && !s.fields[k]) renamed[x.from] = k;
        for (const [k, x] of Object.entries(s.fields)) {
          const to = n.fields[k] ? k : renamed[k], y = to && n.fields[to];
          if (y && !same(x.t, y.t)) return refuse(`${s.name}.${to} changed from ${show(x.t)} to ${show(y.t)}, which needs a migration`, y, { field: `${s.name}.${to}` });
          if (to !== k) { const t = holder(`${s.name}.${k}`); if (t) return refuse(`${s.name}.${k} is still used by ${this.describe(t)}. Save again when it finishes`, null, { field: `${s.name}.${k}`, task: t.fn.name, owner: this.lookup(t.owner)?.name }); }
        }
        moves.push({ s, n, renamed });
      }
      const objs = [], recs = [];
      for (const slot of this.slots) { const o = slot.obj, m = o && moves.find(m => m.s.name === o.type); if (!m) continue; const nf = {}; for (const [k, x] of Object.entries(m.n.fields)) { const src_ = Object.hasOwn(o.f, k) ? k : x.from && m.renamed[x.from] === k ? x.from : null; nf[k] = src_ !== null ? o.f[src_] : this.initial(x, null); if (nf[k]?.over) { const tm = moves.find(q => q.s.name === nf[k].type); if (tm) { const ov = {}; for (const [a, v] of Object.entries(nf[k].over)) { const b = tm.n.fields[a] ? a : tm.renamed[a]; if (b) ov[b] = v; } recs.push([nf[k], ov]); } } } objs.push([o, nf]); }
      const changed = []; for (const m of moves) if (m.s.tuning) for (const [k, y] of Object.entries(m.n.fields)) { const x = m.s.fields[k]; if (x && x.v !== y.v) changed.push({ field: k, from: x.v, to: y.v }); }
      objs.forEach(([o, nf]) => { o.f = nf; }); recs.forEach(([r, ov]) => { r.over = ov; }); this.install(next); this.faults = [];
      return { ok: true, changed, tick: this.tickNo };
    }
    describe(t) { const o = this.lookup(t.owner); return `"${t.fn.name}", which is running on ${o?.name || 'an object'}`; }
    snapshot() { return JSON.stringify(this.slots.map(s => [s.gen, s.obj && [s.obj.type, s.obj.f, s.obj.pos]])); }
  }
  return { compile, World, VolleyError, lex, show, OPS };
})();
if (typeof module !== 'undefined') module.exports = Volley;
