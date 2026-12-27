import type * as Excel from '$excel-wasm/sunnycloud_excel';
import type { FromWorker, ToWorker } from './protocol';

/** The code of the engine did not come: no answer to the file. */
class NotLoaded extends Error {}
const word = () =>
  import('$word-file').catch((cause: unknown) => {
    throw new NotLoaded(String(cause));
  });

/** The Worker's logic, apart from its shell so that tests run it in their own process. */
export function serve(excel: typeof Excel): (question: ToWorker) => Promise<FromWorker> {
  let sheet: Excel.Room | null = null;

  /** Neither engine has to be trusted with the question whether its file has everything. */
  const checked = (original: Uint8Array, saved: Uint8Array) => {
    const lost = excel.lost(original, saved);
    if (lost !== undefined) throw new Error(lost);
    return saved;
  };
  const opened = () => {
    if (sheet === null) throw new Error('there is no workbook');
    return sheet;
  };

  const run = async (question: ToWorker): Promise<Uint8Array | null> => {
    switch (question.call) {
      case 'openSheet':
        sheet = new excel.Room(question.args.state);
        return null;
      case 'editSheet':
        return opened().edit(question.args.edit);
      case 'saveSheet':
        return opened().save();
      case 'openWord': {
        const { open } = await word();
        return open(question.args.file);
      }
      case 'saveWord': {
        const { file, state } = question.args;
        const { save } = await word();
        return checked(file, await save(file, state));
      }
    }
  };

  return async (question) => {
    const { id } = question;
    try {
      return { id, value: await run(question) };
    } catch (cause) {
      return {
        id,
        refused: cause instanceof Error ? cause.message : String(cause),
        broken: cause instanceof WebAssembly.RuntimeError || cause instanceof NotLoaded,
      };
    }
  };
}
