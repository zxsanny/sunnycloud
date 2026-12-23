import { ZipWriter, crc32, memorySink } from '$lib/transfer/parts';

// The smallest documents of the Office Open XML format (ECMA-376) that Word and Excel open without a repair: a zip
// of XML parts, a list of their types, and links between them.
const XML = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n';
const PACKAGE = 'http://schemas.openxmlformats.org/package/2006';
const LINK = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships';
const OFFICE = 'application/vnd.openxmlformats-officedocument';

/** Part name to its type (after `OFFICE.`), the first being the document itself. */
type Part = [name: string, type: string, content: string];

const typesOf = (parts: Part[]) =>
  `<Types xmlns="${PACKAGE}/content-types">` +
  '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>' +
  '<Default Extension="xml" ContentType="application/xml"/>' +
  parts
    .map(([name, type]) => `<Override PartName="/${name}" ContentType="${OFFICE}.${type}+xml"/>`)
    .join('') +
  '</Types>';

const link = (kind: string, target: string) =>
  `<Relationships xmlns="${PACKAGE}/relationships">` +
  `<Relationship Id="rId1" Type="${LINK}/${kind}" Target="${target}"/></Relationships>`;

async function pack(type: string, files: [name: string, content: string][]): Promise<Blob> {
  const zip = new ZipWriter(memorySink());
  const now = new Date();
  for (const [name, content] of files) {
    const bytes = new TextEncoder().encode(XML + content);
    await zip.addFile(name, new Blob([bytes]), crc32(bytes), now);
  }
  return new Blob([(await zip.finish()) as File], { type });
}

/** Name and size in half points. */
const HEADINGS: [name: string, size: number][] = [
  ['Title', 56],
  ['heading 1', 36],
  ['heading 2', 28],
  ['heading 3', 24],
];

function heading([name, size]: [string, number]): string {
  const id = name.replace('heading ', 'Heading');
  const level = /\d/.exec(name);
  return (
    `<w:style w:type="paragraph" w:styleId="${id}"><w:name w:val="${name}"/><w:basedOn w:val="Normal"/>` +
    '<w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="240" w:after="80"/>' +
    (level ? `<w:outlineLvl w:val="${Number(level[0]) - 1}"/>` : '') +
    `</w:pPr><w:rPr><w:b/><w:bCs/><w:sz w:val="${size}"/><w:szCs w:val="${size}"/></w:rPr></w:style>`
  );
}

export function blankDocx(): Promise<Blob> {
  const word = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"';
  const parts: Part[] = [
    [
      'word/document.xml',
      'wordprocessingml.document.main',
      `<w:document ${word}><w:body><w:p/></w:body></w:document>`,
    ],
    // Without it a text starts in Times New Roman 10.
    [
      'word/styles.xml',
      'wordprocessingml.styles',
      `<w:styles ${word}><w:docDefaults><w:rPrDefault><w:rPr>` +
        '<w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="Calibri" w:cs="Calibri"/>' +
        '<w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr></w:rPrDefault></w:docDefaults>' +
        '<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>' +
        HEADINGS.map(heading).join('') +
        '</w:styles>',
    ],
  ];
  return pack(`${OFFICE}.wordprocessingml.document`, [
    ['[Content_Types].xml', typesOf(parts)],
    ['_rels/.rels', link('officeDocument', 'word/document.xml')],
    ['word/_rels/document.xml.rels', link('styles', 'styles.xml')],
    ...parts.map(([name, , content]): [string, string] => [name, content]),
  ]);
}

export function blankXlsx(): Promise<Blob> {
  const sheet = 'xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"';
  const parts: Part[] = [
    [
      'xl/workbook.xml',
      'spreadsheetml.sheet.main',
      `<workbook ${sheet} xmlns:r="${LINK}"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>`,
    ],
    [
      'xl/worksheets/sheet1.xml',
      'spreadsheetml.worksheet',
      `<worksheet ${sheet}><sheetData/></worksheet>`,
    ],
  ];
  return pack(`${OFFICE}.spreadsheetml.sheet`, [
    ['[Content_Types].xml', typesOf(parts)],
    ['_rels/.rels', link('officeDocument', 'xl/workbook.xml')],
    ['xl/_rels/workbook.xml.rels', link('worksheet', 'worksheets/sheet1.xml')],
    ...parts.map(([name, , content]): [string, string] => [name, content]),
  ]);
}
