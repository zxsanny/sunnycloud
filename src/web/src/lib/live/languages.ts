import { StreamLanguage, type StreamParser } from '@codemirror/language';
import type { Extension } from '@codemirror/state';

/** Words of a Windows command file. Nobody ships a grammar for it, and colours need no more than this. */
const BATCH_KEYWORDS =
  /^(?:call|cd|chdir|cls|cmdextversion|copy|defined|del|dir|do|echo|else|endlocal|equ|errorlevel|exist|exit|for|geq|goto|gtr|if|in|leq|lss|md|mkdir|move|neq|not|off|on|path|pause|popd|prompt|pushd|rd|ren|rmdir|set|setlocal|shift|start|title|type)$/i;

export const batch: StreamParser<{ lineStart: boolean }> = {
  name: 'batch',
  startState: () => ({ lineStart: true }),
  token(stream, state) {
    if (stream.sol()) state.lineStart = true;
    if (stream.eatSpace()) return null;
    const { lineStart } = state;
    if (stream.eat('@')) return 'meta';
    state.lineStart = false;
    if (lineStart && (stream.match('::') || stream.match(/^rem(?=\s|$)/i))) {
      stream.skipToEnd();
      return 'comment';
    }
    if (lineStart && stream.match(/^:[^\s:]+/)) return 'labelName';
    if (stream.match(/^"[^"]*"?/)) return 'string';
    if (stream.match(/^%%?~?[\w$]*:?[^%\s"]*%|^%%?~?[a-z]*\w|^%\*|^![^!\s]+!/i))
      return 'variableName';
    if (stream.match(/^\d+\b/)) return 'number';
    if (stream.match(/^[|&<>()=]+/)) {
      // After `&`, `|` or `(` a new command starts.
      state.lineStart = /[|&(]$/.test(stream.current());
      return 'operator';
    }
    const word = stream.match(/^[\w.-]+/);
    if (!word) stream.next();
    return BATCH_KEYWORDS.test(stream.current()) ? 'keyword' : null;
  },
};

const stream = (parser: StreamParser<unknown>) => StreamLanguage.define(parser);
const clike = () => import('@codemirror/legacy-modes/mode/clike');
const javascript = (typescript: boolean, jsx: boolean) => async () =>
  (await import('@codemirror/lang-javascript')).javascript({ typescript, jsx });
const css = async () => (await import('@codemirror/lang-css')).css();
// Someone who types the closing tag as well would get two of them.
const html = async () => (await import('@codemirror/lang-html')).html({ autoCloseTags: false });
const xml = async () => (await import('@codemirror/lang-xml')).xml({ autoCloseTags: false });
const json = async () => (await import('@codemirror/lang-json')).json();
const yaml = async () => (await import('@codemirror/lang-yaml')).yaml();
const shell = async () => stream((await import('@codemirror/legacy-modes/mode/shell')).shell);
const settings = async () =>
  stream((await import('@codemirror/legacy-modes/mode/properties')).properties);

/** The languages by file extension. Each one is a file of its own, loaded when such a text is opened. */
const LANGUAGES: [extensions: string, load: () => Promise<Extension>][] = [
  ['js mjs cjs jsx', javascript(false, true)],
  ['ts', javascript(true, false)],
  ['tsx', javascript(true, true)],
  ['html htm svelte vue', html],
  ['xml svg', xml],
  ['css scss', css],
  ['json jsonl', json],
  ['yaml yml', yaml],
  ['md markdown', async () => (await import('@codemirror/lang-markdown')).markdown()],
  ['py', async () => (await import('@codemirror/lang-python')).python()],
  ['sql', async () => (await import('@codemirror/lang-sql')).sql()],
  ['sh bash zsh', shell],
  ['env gitignore ini conf cfg properties', settings],
  [
    'ps1',
    async () => stream((await import('@codemirror/legacy-modes/mode/powershell')).powerShell),
  ],
  ['bat cmd', () => Promise.resolve(stream(batch as StreamParser<unknown>))],
  ['toml', async () => stream((await import('@codemirror/legacy-modes/mode/toml')).toml)],
  ['diff patch', async () => stream((await import('@codemirror/legacy-modes/mode/diff')).diff)],
  ['rb', async () => stream((await import('@codemirror/legacy-modes/mode/ruby')).ruby)],
  ['pl', async () => stream((await import('@codemirror/legacy-modes/mode/perl')).perl)],
  ['lua', async () => stream((await import('@codemirror/legacy-modes/mode/lua')).lua)],
  ['go', async () => stream((await import('@codemirror/legacy-modes/mode/go')).go)],
  ['rs', async () => stream((await import('@codemirror/legacy-modes/mode/rust')).rust)],
  ['swift', async () => stream((await import('@codemirror/legacy-modes/mode/swift')).swift)],
  ['c h', async () => stream((await clike()).c)],
  ['cc cpp hpp', async () => stream((await clike()).cpp)],
  ['cs', async () => stream((await clike()).csharp)],
  // PHP has no grammar of its own here; its code reads like C, and the page around it stays plain.
  ['java php', async () => stream((await clike()).java)],
  ['kt', async () => stream((await clike()).kotlin)],
  ['dart', async () => stream((await clike()).dart)],
];

const loaders = new Map(
  LANGUAGES.flatMap(([extensions, load]) => extensions.split(' ').map((one) => [one, load])),
);

/** The colours of a file by its name; null for plain text and anything unknown. */
export async function languageOf(name: string): Promise<Extension | null> {
  const load = loaders.get(name.slice(name.lastIndexOf('.') + 1).toLowerCase());
  return load ? load() : null;
}
