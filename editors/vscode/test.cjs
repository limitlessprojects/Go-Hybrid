// Run with Node, vscode-textmate and vscode-oniguruma. See README.md.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const tm = require('vscode-textmate');
const onig = require('vscode-oniguruma');
const manifest = require('./package.json');

async function main() {
  const wasm = fs.readFileSync(require.resolve('vscode-oniguruma/release/onig.wasm'));
  await onig.loadWASM(wasm.buffer.slice(wasm.byteOffset, wasm.byteOffset + wasm.byteLength));
  const entry = manifest.contributes.grammars[0];
  const registry = new tm.Registry({
    onigLib: Promise.resolve({
      createOnigScanner: patterns => new onig.OnigScanner(patterns),
      createOnigString: line => new onig.OnigString(line),
    }),
    loadGrammar: async scope => scope === entry.scopeName
      ? tm.parseRawGrammar(fs.readFileSync(path.join(__dirname, entry.path), 'utf8'), entry.path)
      : null,
  });
  const grammar = await registry.loadGrammar(entry.scopeName);
  const language = manifest.contributes.languages.find(lang => lang.id === entry.language);
  assert.ok(language);
  assert.ok(!language.extensions?.includes('.hy'));
  assert.deepEqual(require(language.configuration).comments, { lineComment: '//', blockComment: ['/*', '*/'] });

  function check(line, expectations, state = tm.INITIAL) {
    const result = grammar.tokenizeLine(line, state);
    for (const [needle, scope] of expectations) {
      const offset = line.indexOf(needle);
      assert.notEqual(offset, -1, needle);
      const token = result.tokens.find(t => t.startIndex <= offset && offset < t.endIndex);
      assert.equal(token.scopes.at(-1), scope + '.hybrid', needle);
    }
    return result.ruleStack;
  }
  check('pub fn main() { task f() // "hello"', [
    ['pub', 'storage.type'], ['fn', 'storage.type.function'], ['main', 'entity.name.function'],
    ['task', 'keyword.control'], ['"hello"', 'comment.line.double-slash'],
  ]);
  check('s := "{{literal}} {fn_call({x: true})} tail"', [
    ['{{', 'constant.character.escape'], ['literal', 'string.quoted.double'],
    ['{fn', 'punctuation.section.interpolation.begin'], ['true', 'constant.language'],
    ['} tail', 'punctuation.section.interpolation.end'], ['tail', 'string.quoted.double'],
  ]);
  check('s := "outer {f("inner {false}")} tail"', [
    ['inner', 'string.quoted.double'], ['false', 'constant.language'], ['tail', 'string.quoted.double'],
  ]);
  check("raw := `{task} // not a comment`; ch := '\\u{1F600}'", [
    ['task', 'string.quoted.other.raw'], ['//', 'string.quoted.other.raw'],
    ['\\u{1F600}', 'constant.character.escape'],
  ]);
  const comment = check('/* fn task', [['task', 'comment.block']]);
  check('still comment */ let n = 1', [['still', 'comment.block'], ['let', 'storage.type']], comment);
  const raw = check('s := `raw', [['raw', 'string.quoted.other.raw']]);
  check('task` // end', [['task', 'string.quoted.other.raw'], ['//', 'comment.line.double-slash']], raw);
  check('1..8 2..=9 0xDe_ad 0b10 0o17 .5 2. 1_000 1e-9', [
    ['1..', 'constant.numeric'], ['..8', 'keyword.operator.range'], ['8', 'constant.numeric'],
    ['..=', 'keyword.operator.range'], ['9', 'constant.numeric'],
    ...['0xDe_ad','0b10','0o17','.5','2. ','1_000','1e-9'].map(s => [s, 'constant.numeric']),
  ]);
  const examples = path.resolve(__dirname, '../../examples');
  let files = 0;
  let lines = 0;
  for (const dir of fs.readdirSync(examples).filter(s => /^\d\d-/.test(s)).sort()) {
    const source = fs.readFileSync(path.join(examples, dir, 'program.hy'), 'utf8');
    let state = tm.INITIAL;
    for (const line of source.split(/\r?\n/)) {
      const result = grammar.tokenizeLine(line, state);
      state = result.ruleStack;
      lines++;
    }
    assert.equal(state.depth, 1, dir + ' ended inside a lexical scope');
    files++;
  }
  assert.ok(files > 0);
  console.log('Passed token scope checks and tokenized ' + files + ' shipped examples (' + lines + ' lines).');
}

main().catch(error => { console.error(error); process.exitCode = 1; });
