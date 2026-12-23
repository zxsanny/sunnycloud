import { createYrsSession, type YrsSession } from '@betteroffice/docx/yrs';
import { strToU8, zipSync } from 'fflate';
import { ROOM } from './liveRoom';

const u32 = (value: number) => {
  const bytes = Buffer.alloc(4);
  bytes.writeUInt32LE(value);
  return bytes;
};

const WORD = 'http://schemas.openxmlformats.org/wordprocessingml/2006/main';
const PACKAGE = 'http://schemas.openxmlformats.org/package/2006';
const LINK = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships';
const TYPE = 'application/vnd.openxmlformats-officedocument.wordprocessingml';
const links = (...all: [kind: string, target: string][]) =>
  `<Relationships xmlns="${PACKAGE}/relationships">${all
    .map(
      ([kind, target], at) =>
        `<Relationship Id="rId${at + 1}" Type="${LINK}/${kind}" Target="${target}"/>`,
    )
    .join('')}</Relationships>`;
const style = (id: string, name: string, more = '') =>
  `<w:style w:type="paragraph" ${more} w:styleId="${id}"><w:name w:val="${name}"/><w:next w:val="Normal"/></w:style>`;

const DRAWING = 'http://schemas.openxmlformats.org/drawingml/2006';
/** One red point, shown as a square of an inch. */
const RED =
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC';
const PICTURE =
  `<w:r><w:drawing><wp:inline xmlns:wp="${DRAWING}/wordprocessingDrawing"><wp:extent cx="914400" cy="914400"/>` +
  `<wp:docPr id="1" name="Red"/><a:graphic xmlns:a="${DRAWING}/main"><a:graphicData uri="${DRAWING}/picture">` +
  `<pic:pic xmlns:pic="${DRAWING}/picture"><pic:nvPicPr><pic:cNvPr id="1" name="Red"/><pic:cNvPicPr/></pic:nvPicPr>` +
  `<pic:blipFill><a:blip xmlns:r="${LINK}" r:embed="rId2"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>` +
  '<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="914400" cy="914400"/></a:xfrm>' +
  '<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>';

const docx = (paragraph: string, rels: string, more: Record<string, Uint8Array> = {}) =>
  Buffer.from(
    zipSync({
      '[Content_Types].xml': strToU8(
        `<Types xmlns="${PACKAGE}/content-types"><Default Extension="png" ContentType="image/png"/>` +
          '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>' +
          `<Override PartName="/word/document.xml" ContentType="${TYPE}.document.main+xml"/>` +
          `<Override PartName="/word/styles.xml" ContentType="${TYPE}.styles+xml"/></Types>`,
      ),
      '_rels/.rels': strToU8(links(['officeDocument', 'word/document.xml'])),
      'word/_rels/document.xml.rels': strToU8(rels),
      'word/document.xml': strToU8(
        `<w:document xmlns:w="${WORD}"><w:body><w:p>${paragraph}</w:p></w:body></w:document>`,
      ),
      'word/styles.xml': strToU8(
        `<w:styles xmlns:w="${WORD}">${style('Normal', 'Normal', 'w:default="1"')}${style('Heading1', 'heading 1')}</w:styles>`,
      ),
      ...more,
    }),
  );

/** A document with one empty paragraph and a heading style. */
export const emptyDocx = () => docx('', links(['styles', 'styles.xml']));

/** A document with a red square in it. */
export const pictureDocx = () =>
  docx(PICTURE, links(['styles', 'styles.xml'], ['image', 'media/red.png']), {
    'word/media/red.png': Buffer.from(RED, 'base64'),
  });

/** The server's side of `live_edit.md`, "A Word document", for any number of people. It does not save. */
export class WordRoom {
  private readonly people = new Map<number, { name: string; tell: (frame: Buffer) => void }>();
  private last = 0;

  private constructor(
    private readonly file: Buffer,
    private readonly session: YrsSession,
  ) {}

  static async of(file: Buffer): Promise<WordRoom> {
    const session = await createYrsSession();
    session.openDocx(file, true);
    return new WordRoom(file, session);
  }

  get text(): string[] {
    return this.session.paragraphs('body').map(({ text }) => text);
  }

  /** Whether some text of the document has the mark. */
  has(mark: string): boolean {
    return this.session
      .paragraphs('body')
      .flatMap(({ paraId }) => this.session.paragraphSegments('body', paraId) ?? [])
      .some((part) => part.kind === 'text' && Boolean(part.attributes[mark]));
  }

  /** Somebody comes; what they send goes into the function returned. */
  enter(name: string, tell: (frame: Buffer) => void): (frame: Buffer) => void {
    const me = (this.last += 1);
    const others = (frame: Buffer) => {
      for (const [person, one] of this.people) if (person !== me) one.tell(frame);
    };
    const id = Buffer.from(ROOM.replaceAll('-', ''), 'hex');
    tell(Buffer.concat([Buffer.of(0x20, 1), u32(me), Buffer.of(1), id, Buffer.of(8)]));
    return (frame) => {
      const rest = frame.subarray(5);
      switch (frame[0]) {
        case 0x01: {
          const parts = [
            frame.length > 17 ? Buffer.alloc(0) : this.file,
            this.session.encodeState(),
          ];
          tell(
            Buffer.concat([Buffer.of(0x21), ...parts.flatMap((part) => [u32(part.length), part])]),
          );
          for (const [person, one] of this.people) tell(met(person, one.name));
          this.people.set(me, { name, tell });
          others(met(me, name));
          break;
        }
        case 0x02:
          this.session.applyUpdate(rest);
          tell(Buffer.concat([Buffer.of(0x23), frame.subarray(1, 5)]));
          others(Buffer.concat([Buffer.of(0x22), rest]));
          break;
        case 0x03:
          others(Buffer.concat([Buffer.of(0x26), u32(me), frame.subarray(1)]));
          break;
      }
    };
  }
}

const met = (person: number, name: string) =>
  Buffer.concat([Buffer.of(0x24), u32(person), Buffer.of(1), Buffer.from(name)]);
